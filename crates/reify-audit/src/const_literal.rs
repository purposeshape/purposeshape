//! The const struct-literal reader PDROP and PVAC share: every `const` or
//! `static` literal typed one named struct in one Rust source file, read as
//! text by the literal's delimiters, because `reify-audit` links neither
//! `syn` nor the crates that define those structs. A pattern supplies only its
//! own grammar, a callback over the [`Tokens`] after the header's `=`.
//!
//! - **Discovery.** A header is a line outside every `#[cfg(test)]` item
//!   whose code holds a `const` or `static` (`mut` allowed) typed the named
//!   struct, optionally path-qualified, and initialised with `=`. Comments are
//!   invisible, so a commented-out header is none, and a type whose last path
//!   segment merely ends in the name (`StaleUndeclaredWrite` for
//!   `UndeclaredWrite`) is not that type. The literal may start on the next
//!   line.
//! - **Strays.** [`read_literals`] is header-only: a literal of the type that
//!   is not a header's own (an element of a `const ALL: &[T]`, a fn's value,
//!   a match-arm value `=> T { .. }`) is not seen. That is PDROP's reader.
//!   [`read_literals_and_strays`], which PVAC reads with, also reports each
//!   such stray as an [`Unreadable`] at its line. A stray is the name (optionally path-qualified) followed by `{`,
//!   outside test items and every header's tokenized lines, unless the token
//!   before it makes it a definition (`struct`, `enum`, `union`, `trait`), an
//!   impl (`impl`, `impl<..>`, `for`), a return type (`->`) or a `let` or
//!   `for` pattern. Any other destructuring pattern (a match arm, an
//!   `if let Some(T { .. })`, a parameter) reads as a stray too.
//! - **Reading.** Each header's grammar result is returned in source order,
//!   or an [`Unreadable`] at the header line carrying the grammar's reason; a
//!   header literal outside the grammar is never silently skipped, and
//!   reading resumes at the next header. The readers ([`Tokens::string`],
//!   [`Tokens::task_number`], [`Tokens::slice`], [`Tokens::braced_fields`],
//!   ..) name what they were reading and the token found, or the end of file.
//! - **Lines.** Every token carries its 1-based line, so a grammar can place
//!   an entry at the line of its own literal.

use crate::source_shape::{
    BraceMode, CodeLine, CodeView, CommentSyntax, TEST_ONLY_STRICT, test_line_mask,
};
use std::collections::VecDeque;
use std::fmt;

/// A header whose literal departs from the grammar reading it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unreadable {
    /// The 1-based line of the header.
    pub(crate) line: usize,
    /// What was expected, naming the field and the token found.
    pub(crate) reason: String,
}

/// Every header literal typed `type_name` in `content`, in source order:
/// each one `grammar` reads, and each header whose literal it cannot read.
/// `grammar` is handed the tokens after the header's `=` and the header's
/// line. Discovery is header-only: a literal that is not a header's own is
/// not seen ([`read_literals_and_strays`] reports it).
pub(crate) fn read_literals<T>(
    content: &str,
    type_name: &str,
    grammar: impl FnMut(&mut Tokens<'_, '_>, usize) -> Result<T, String>,
) -> Vec<Result<T, Unreadable>> {
    read(content, type_name, Strays::Ignore, grammar)
}

/// [`read_literals`], plus an [`Unreadable`] at the line of each stray
/// literal: a `type_name { .. }` struct literal outside every `#[cfg(test)]`
/// item that no header's literal holds, such as an array element, a fn's
/// value or a match-arm value. Each is in source order among the headers'
/// results.
pub(crate) fn read_literals_and_strays<T>(
    content: &str,
    type_name: &str,
    grammar: impl FnMut(&mut Tokens<'_, '_>, usize) -> Result<T, String>,
) -> Vec<Result<T, Unreadable>> {
    read(content, type_name, Strays::Report, grammar)
}

/// Whether a read reports the literals no header holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Strays {
    Ignore,
    Report,
}

/// The one discovery loop behind [`read_literals`] and
/// [`read_literals_and_strays`].
fn read<T>(
    content: &str,
    type_name: &str,
    strays: Strays,
    mut grammar: impl FnMut(&mut Tokens<'_, '_>, usize) -> Result<T, String>,
) -> Vec<Result<T, Unreadable>> {
    if !content.contains(type_name) {
        return Vec::new();
    }
    let view = CodeView::new(content, CommentSyntax::Slash);
    let in_test = test_line_mask(&view, TEST_ONLY_STRICT, BraceMode::LiteralAware);
    let lines = view.lines();
    // The lines a stray could be on: outside test items, and not tokenized
    // by any header's grammar.
    let mut open: Vec<bool> = in_test.iter().map(|test| !test).collect();
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if in_test[index] || !line.code().contains(type_name) {
            continue;
        }
        let header = tokenize(line.code(), index + 1);
        let Some(after_eq) = header_initialiser(&header, type_name) else {
            continue;
        };
        let mut tokens = Tokens {
            lines,
            next_line: index + 1,
            pending: header.into_iter().skip(after_eq).collect(),
        };
        let read = grammar(&mut tokens, index + 1).map_err(|reason| Unreadable {
            line: index + 1,
            reason,
        });
        open[index..tokens.next_line].fill(false);
        found.push((index + 1, read));
    }
    if strays == Strays::Report {
        found.extend(stray_lines(lines, &open, type_name).into_iter().map(|line| {
            let unreadable = Unreadable {
                line,
                reason: format!(
                    "a `{type_name} {{ .. }}` literal that is not the initialiser of its own \
                     `const` or `static` typed `{type_name}` (an array element, a fn's value, \
                     or a match-arm value), so no reader can place it; give it its own const (a destructuring \
                     pattern reads as one too: destructure with `let`)"
                ),
            };
            (line, Err(unreadable))
        }));
        found.sort_by_key(|(line, _)| *line);
    }
    found.into_iter().map(|(_, read)| read).collect()
}

/// The 1-based line of each `type_name { .. }` struct literal on the lines
/// `open` marks, read as one token stream: the name, optionally
/// path-qualified, followed by `{`, unless [`names_no_literal`] says the
/// tokens before its path make it something else: `->`'s `>` and the `>`
/// closing an `impl<..>` list do, while a `=>` arm value is a literal.
fn stray_lines(lines: &[CodeLine<'_>], open: &[bool], type_name: &str) -> Vec<usize> {
    let tokens: Vec<Token> = lines
        .iter()
        .enumerate()
        .filter(|&(index, _)| open[index])
        .flat_map(|(index, line)| tokenize(line.code(), index + 1))
        .collect();
    let mut found = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let Tok::Ident(name) = &token.tok else {
            continue;
        };
        if name != type_name || tokens.get(at + 1).map(|t| &t.tok) != Some(&Tok::Punct('{')) {
            continue;
        }
        let mut start = at;
        while start >= 2
            && tokens[start - 1].tok == Tok::PathSep
            && matches!(tokens[start - 2].tok, Tok::Ident(_))
        {
            start -= 2;
        }
        if start >= 1 && tokens[start - 1].tok == Tok::PathSep {
            start -= 1;
        }
        if !names_no_literal(&tokens, start) {
            found.push(token.line);
        }
    }
    found
}

/// Whether the tokens before a `Name {` whose path starts at `start` make it
/// something other than a struct literal: the name being defined or
/// implemented (`struct`, `enum`, `union`, `trait`, `impl`, the `>` closing
/// an `impl<..>` generic list, `impl Trait for`), a return type (the `>` of
/// `->`), or a `let` or `for` pattern. Any other `>`, such as the `>` of a
/// `=>` match arm, leaves a literal: a match-arm value is a stray.
fn names_no_literal(tokens: &[Token], start: usize) -> bool {
    let Some(before) = start.checked_sub(1) else {
        return false;
    };
    match &tokens[before].tok {
        Tok::Ident(word) => matches!(
            word.as_str(),
            "struct" | "enum" | "union" | "trait" | "impl" | "for" | "let"
        ),
        Tok::Punct('>') => {
            is_arrow_half(tokens, before, '-') || closes_impl_generics(tokens, before)
        }
        _ => false,
    }
}

/// Whether the `>` at `at` is the second half of an arrow whose first half
/// is `first`: `-` for `->`, `=` for `=>`.
fn is_arrow_half(tokens: &[Token], at: usize, first: char) -> bool {
    at.checked_sub(1)
        .is_some_and(|i| tokens[i].tok == Tok::Punct(first))
}

/// Whether the `>` at `at` closes a generic list opened directly after
/// `impl`. Scanning back, an arrow's `>` (`->`, `=>`) is no bracket, any
/// other `>` opens a level and `<` closes one; a `{`, `}`, `;` or the start
/// of the stream ends the scan with no list, since an impl header's generic
/// list holds none of those.
fn closes_impl_generics(tokens: &[Token], at: usize) -> bool {
    let mut depth = 1usize;
    for i in (0..at).rev() {
        match tokens[i].tok {
            Tok::Punct('>') if !is_arrow_half(tokens, i, '-') && !is_arrow_half(tokens, i, '=') => {
                depth += 1;
            }
            Tok::Punct('<') => {
                depth -= 1;
                if depth == 0 {
                    return i
                        .checked_sub(1)
                        .is_some_and(|b| matches!(&tokens[b].tok, Tok::Ident(kw) if kw == "impl"));
                }
            }
            Tok::Punct('{' | '}' | ';') => return false,
            _ => {}
        }
    }
    false
}

/// The index of the token after the `=` of a `const`/`static` header typed
/// `type_name`, or `None` when `tokens` hold no such header.
fn header_initialiser(tokens: &[Token], type_name: &str) -> Option<usize> {
    let start = tokens
        .iter()
        .position(|t| matches!(&t.tok, Tok::Ident(kw) if kw == "const" || kw == "static"))?;
    let mut i = start + 1;
    if matches!(&tokens.get(i)?.tok, Tok::Ident(kw) if kw == "mut") {
        i += 1;
    }
    let (Tok::Ident(_), Tok::Punct(':')) = (&tokens.get(i)?.tok, &tokens.get(i + 1)?.tok) else {
        return None;
    };
    i += 2;
    let last = loop {
        let Tok::Ident(segment) = &tokens.get(i)?.tok else {
            return None;
        };
        i += 1;
        if tokens.get(i).map(|t| &t.tok) != Some(&Tok::PathSep) {
            break segment;
        }
        i += 1;
    };
    (last == type_name && tokens.get(i).map(|t| &t.tok) == Some(&Tok::Punct('='))).then_some(i + 1)
}

/// One lexical token of a literal.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    /// A string literal, escapes decoded.
    Str(String),
    /// An integer literal, verbatim.
    Int(String),
    Ident(String),
    /// `::`.
    PathSep,
    /// Any other single character outside a literal.
    Punct(char),
    /// A string literal the lexer cannot read: unclosed on its line, or
    /// holding an escape it does not know.
    BadStr(String),
}

impl fmt::Display for Tok {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Tok::Str(text) => write!(f, "{text:?}"),
            Tok::Int(text) | Tok::Ident(text) => write!(f, "`{text}`"),
            Tok::PathSep => f.write_str("`::`"),
            Tok::Punct(c) => write!(f, "`{c}`"),
            Tok::BadStr(why) => write!(f, "a string literal that {why}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    tok: Tok,
    line: usize,
}

/// The tokens of `code`, one line's code view, all at line `line`.
fn tokenize(code: &str, line: usize) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = code.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let tok = match c {
            c if c.is_whitespace() => continue,
            '"' => string_literal(&mut chars),
            ':' if chars.peek().map(|&(_, n)| n) == Some(':') => {
                chars.next();
                Tok::PathSep
            }
            c if c.is_ascii_digit() || c.is_alphabetic() || c == '_' => {
                let mut end = at + c.len_utf8();
                while let Some(&(next_at, n)) = chars.peek() {
                    if !(n.is_alphanumeric() || n == '_') {
                        break;
                    }
                    end = next_at + n.len_utf8();
                    chars.next();
                }
                let word = code[at..end].to_string();
                if c.is_ascii_digit() {
                    Tok::Int(word)
                } else {
                    Tok::Ident(word)
                }
            }
            c => Tok::Punct(c),
        };
        tokens.push(Token { tok, line });
    }
    tokens
}

/// The string literal whose opening quote was just consumed from `chars`.
fn string_literal(chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>) -> Tok {
    let mut text = String::new();
    while let Some((_, c)) = chars.next() {
        match c {
            '"' => return Tok::Str(text),
            '\\' => match chars.next().map(|(_, e)| e) {
                Some('"') => text.push('"'),
                Some('\\') => text.push('\\'),
                Some('\'') => text.push('\''),
                Some('n') => text.push('\n'),
                Some('t') => text.push('\t'),
                Some('r') => text.push('\r'),
                Some('0') => text.push('\0'),
                Some(other) => {
                    // Drain the rest of the literal so its quote cannot be
                    // read as the start of another one.
                    for (_, c) in chars.by_ref() {
                        if c == '"' {
                            break;
                        }
                    }
                    return Tok::BadStr(format!("holds the unsupported escape `\\{other}`"));
                }
                None => break,
            },
            c => text.push(c),
        }
    }
    Tok::BadStr("is not closed on its line".to_string())
}

/// A lazy token stream over the code of `lines` from `next_line` on, after
/// the `pending` tokens.
pub(crate) struct Tokens<'v, 'a> {
    lines: &'v [CodeLine<'a>],
    next_line: usize,
    pending: VecDeque<Token>,
}

impl Tokens<'_, '_> {
    fn fill(&mut self) {
        while self.pending.is_empty() && self.next_line < self.lines.len() {
            let index = self.next_line;
            self.next_line += 1;
            self.pending = tokenize(self.lines[index].code(), index + 1).into();
        }
    }

    fn peek(&mut self) -> Option<&Token> {
        self.fill();
        self.pending.front()
    }

    fn next(&mut self) -> Option<Token> {
        self.fill();
        self.pending.pop_front()
    }

    /// The next token when it is the punctuation `c`, else an error naming
    /// `what` was being read and the token found instead.
    fn punct(&mut self, c: char, what: &str) -> Result<(), String> {
        match self.next() {
            Some(Token {
                tok: Tok::Punct(p), ..
            }) if p == c => Ok(()),
            other => Err(expected(&format!("`{c}`"), what, other)),
        }
    }

    /// Consume `c` when it is next; `true` when it was.
    fn eat(&mut self, c: char) -> bool {
        let found = matches!(self.peek(), Some(Token { tok: Tok::Punct(p), .. }) if *p == c);
        if found {
            self.next();
        }
        found
    }

    /// A string literal and its line.
    pub(crate) fn string(&mut self, what: &str) -> Result<(String, usize), String> {
        match self.next() {
            Some(Token {
                tok: Tok::Str(text),
                line,
            }) => Ok((text, line)),
            other => Err(expected("a string literal", what, other)),
        }
    }

    /// An identifier.
    fn ident(&mut self, what: &str) -> Result<String, String> {
        match self.next() {
            Some(Token {
                tok: Tok::Ident(name),
                ..
            }) => Ok(name),
            other => Err(expected("a field name", what, other)),
        }
    }

    /// A task number: an integer literal, `_` separators allowed, that fits
    /// a `u32`.
    pub(crate) fn task_number(&mut self, what: &str) -> Result<u32, String> {
        match self.next() {
            Some(Token {
                tok: Tok::Int(text),
                line,
            }) => text.replace('_', "").parse().map_err(|_| {
                expected(
                    "a task number",
                    what,
                    Some(Token {
                        tok: Tok::Int(text),
                        line,
                    }),
                )
            }),
            other => Err(expected("a task number", what, other)),
        }
    }

    /// `None`, or `Some(<task number>)`.
    pub(crate) fn optional_task_number(&mut self, what: &str) -> Result<Option<u32>, String> {
        match self.next() {
            Some(Token {
                tok: Tok::Ident(word),
                ..
            }) if word == "None" => Ok(None),
            Some(Token {
                tok: Tok::Ident(word),
                ..
            }) if word == "Some" => {
                self.punct('(', what)?;
                let number = self.task_number(what)?;
                self.punct(')', what)?;
                Ok(Some(number))
            }
            other => Err(expected("`None` or `Some(<task number>)`", what, other)),
        }
    }

    /// A struct path, optionally qualified, whose last segment is `name`.
    pub(crate) fn path_to(&mut self, name: &str, what: &str) -> Result<(), String> {
        loop {
            match self.next() {
                Some(Token {
                    tok: Tok::Ident(segment),
                    ..
                }) => {
                    if self.peek().map(|t| &t.tok) == Some(&Tok::PathSep) {
                        self.next();
                        continue;
                    }
                    if segment == name {
                        return Ok(());
                    }
                    return Err(format!(
                        "{what}: expected `{name} {{ .. }}`, found `{segment}`"
                    ));
                }
                other => return Err(expected(&format!("`{name} {{ .. }}`"), what, other)),
            }
        }
    }

    /// `&[ item, .. ]`, each item read by `item`, trailing comma allowed.
    pub(crate) fn slice<T>(
        &mut self,
        what: &str,
        mut item: impl FnMut(&mut Self) -> Result<T, String>,
    ) -> Result<Vec<T>, String> {
        self.punct('&', what)?;
        self.punct('[', what)?;
        let mut items = Vec::new();
        loop {
            if self.eat(']') {
                return Ok(items);
            }
            items.push(item(self)?);
            if !self.eat(',') {
                self.punct(']', what)?;
                return Ok(items);
            }
        }
    }

    /// `{ name: value, .. }`, each field read by `field` and given exactly
    /// once, trailing comma allowed; `fields` are the names it accepts. A
    /// struct update (`..base`) is an error naming the first field not given.
    pub(crate) fn braced_fields(
        &mut self,
        what: &str,
        fields: &[&str],
        mut field: impl FnMut(&mut Self, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        self.punct('{', what)?;
        let mut seen: Vec<&str> = Vec::new();
        loop {
            if self.eat('}') {
                break;
            }
            if self.eat('.') {
                return Err(match fields.iter().find(|f| !seen.contains(f)) {
                    Some(missing) => format!(
                        "{what}: struct-update `..` is outside the grammar, so field \
                         `{missing}` is not given; write every field out"
                    ),
                    None => format!("{what}: struct-update `..` is outside the grammar"),
                });
            }
            let name = self.ident(what)?;
            let Some(&known) = fields.iter().find(|f| **f == name) else {
                return Err(format!("{what}: unknown field `{name}`"));
            };
            if seen.contains(&known) {
                return Err(format!("{what}: field `{known}` is given twice"));
            }
            seen.push(known);
            self.punct(':', &format!("{what}: field `{known}`"))?;
            field(self, known)?;
            if !self.eat(',') {
                self.punct('}', what)?;
                break;
            }
        }
        match fields.iter().find(|f| !seen.contains(f)) {
            Some(missing) => Err(format!("{what}: field `{missing}` is missing")),
            None => Ok(()),
        }
    }
}

/// "<what>: expected <wanted>, found <token at its line | end of file>".
fn expected(wanted: &str, what: &str, found: Option<Token>) -> String {
    match found {
        Some(Token { tok, line }) => {
            format!("{what}: expected {wanted}, found {tok} at line {line}")
        }
        None => format!("{what}: expected {wanted}, found end of file"),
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

    /// Literals typed `UndeclaredWrite` in every position a struct literal
    /// can take besides a header, beside every non-literal use of the name.
    const STRAYS: &str = r#"pub struct UndeclaredWrite {
    pub field: &'static str,
}

impl UndeclaredWrite {
    pub fn field(&self) -> &str { self.field }
}

impl<'a> UndeclaredWrite {}

impl fmt::Display for UndeclaredWrite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let UndeclaredWrite { field, .. } = self;
        for UndeclaredWrite { field, .. } in WRITES {}
        Ok(())
    }
}

pub(crate) const GOOD: UndeclaredWrite = UndeclaredWrite { structure: "S", field: "g", owner: 2 };

pub(crate) const ALL: &[UndeclaredWrite] = &[
    UndeclaredWrite { structure: "S", field: "a", owner: 1 },
    reify_ir::field_disposition::UndeclaredWrite { structure: "S", field: "b", owner: 1 },
];

fn admitted() -> UndeclaredWrite {
    UndeclaredWrite { structure: "S", field: "c", owner: 1 }
}

fn admitted_by_path() -> crate::m::UndeclaredWrite {
    Some(::reify_ir::UndeclaredWrite {
        structure: "S", field: "d", owner: 1 }).unwrap()
}

fn picked(k: u8) -> UndeclaredWrite {
    match k {
        0 => UndeclaredWrite { structure: "S", field: "e", owner: 1 },
        _ => reify_ir::UndeclaredWrite { structure: "S", field: "f", owner: 1 },
    }
}

fn pick(k: u8) -> UndeclaredWrite { match k { 0 => ::reify_ir::UndeclaredWrite { structure: "S", field: "h", owner: 1 }, _ => GOOD } }

impl<T: Into<Vec<u8>>> UndeclaredWrite {}

impl<F: Fn() -> u8> UndeclaredWrite {}

const STALE: StaleUndeclaredWrite = StaleUndeclaredWrite { entry: GOOD };
// const OLD: &[UndeclaredWrite] = &[UndeclaredWrite { structure: "S", field: "o", owner: 1 }];

#[cfg(test)]
mod tests {
    const STUBS: &[UndeclaredWrite] = &[UndeclaredWrite { structure: "S", field: "t", owner: 3 }];
}
"#;

    /// (6) With strays reported, each literal that is not a header's own is
    /// an `Unreadable` at its line, in source order beside the headers: an
    /// array element (first or later, path-qualified or not), a fn's value
    /// (tail or inside a call) and a match-arm value (plain, path-qualified
    /// or leading-`::`, one arm per line or all on the `->` line). The
    /// type's definition, its impls (an `impl<..>` list holding nested
    /// `<..>` or an arrow included), a return type, a `let` or `for`
    /// pattern, a header's own literal, a different type that ends in the
    /// name, a comment and a test item are not strays.
    #[test]
    fn strays_are_reported_at_their_lines_and_non_literals_are_not() {
        let read = read_literals_and_strays(STRAYS, "UndeclaredWrite", undeclared_write);
        let lines: Vec<Result<usize, usize>> = read
            .iter()
            .map(|read| match read {
                Ok(write) => Ok(write.line),
                Err(unreadable) => Err(unreadable.line),
            })
            .collect();
        assert_eq!(
            lines,
            [
                Ok(19),
                Err(22),
                Err(23),
                Err(27),
                Err(31),
                Err(37),
                Err(38),
                Err(42)
            ],
            "{read:#?}"
        );
        for read in &read[1..] {
            let unreadable = read.as_ref().expect_err("a stray is unreadable");
            assert!(
                unreadable.reason.contains("own `const` or `static`"),
                "the reason must say what a stray lacks: {unreadable:?}"
            );
        }
    }

    /// (7) Without strays reported, discovery is header-only, as PDROP reads
    /// it: the same file yields its one header.
    #[test]
    fn header_only_reading_ignores_strays() {
        assert_eq!(header_lines(STRAYS, "UndeclaredWrite"), [19]);
    }
}
