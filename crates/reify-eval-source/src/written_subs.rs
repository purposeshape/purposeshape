//! The source text of each sub and keyed entry a definition writes, split at
//! its body, so that a message can show the sub as written with a claim
//! added to it (docs/prds/solve-on-the-core.md 5.7 and 5.8; leaf ψ₅,
//! #12089). Nothing is rendered from the syntax tree: the text outside the
//! body, and what the body holds already, are the source's own.
//!
//! The split follows the spans the tree has. The header ends where its
//! guard does, else after its type arguments; the tail begins at the `at`
//! before the pose. The span of a pose in parentheses leaves them out, and
//! the grammar puts nothing else between the `at` and a pose, so the `at` is
//! what stands before the span once spaces and opening parentheses are
//! dropped. A brace, a parenthesis or an `at` is looked for only outside
//! comments and string literals.
//!
//! It is kept beside the lowered table, not on [`crate::Member`]: a sub's
//! text is no part of the content results are keyed by.

use std::collections::{HashMap, HashSet};

use reify_ast::{ColonBody, SubDecl, SubForm};
use reify_core::{PathElement, PathKey, PathStep, SourceSpan};

use crate::module_context::{ModuleContext, identifier};

/// What stands between two items of a body written on one line.
const BETWEEN: &str = "   ";

/// The subs and keyed entries of one definition's own text. One written in
/// braces or in a port's body is not among them.
#[derive(Debug, Default)]
pub(crate) struct WrittenSubs {
    /// For each instance the text writes, by its steps below the definition's
    /// own, its declarations in table order, into branches, one in each of
    /// two branches or a trait's beside the definition's own: the order
    /// [`crate::table_walk::written_instances`] gives them over a walk of the
    /// table, one the table rejects counted. `None` for a form with no body
    /// to split.
    by_instance: HashMap<Vec<PathStep>, Vec<Option<WrittenSub>>>,
}

impl WrittenSubs {
    /// Records the sub `sub`, written in `text`, the declarations before it
    /// recorded already: a list writes no instance, a keyed sub one for each
    /// entry, the first of a key written again, and any other form one.
    pub(crate) fn record(&mut self, sub: &SubDecl, text: &ModuleContext<'_>) {
        match &sub.form {
            SubForm::Collection { .. } => {}
            SubForm::Colon {
                body: Some(ColonBody::Keyed(entries)),
                ..
            } => {
                let mut keys = HashSet::new();
                for entry in entries.iter().filter(|entry| keys.insert(&entry.key)) {
                    let key = PathElement::Key(PathKey::new(entry.key.as_str()));
                    let written = WrittenSub::of_entry(text.source(entry.span));
                    self.insert(sub, Some(key), Some(written));
                }
            }
            SubForm::Instantiation { .. } | SubForm::Colon { .. } | SubForm::Derived(_) => {
                self.insert(sub, None, WrittenSub::of(sub, text.source(sub.span)));
            }
        }
    }

    fn insert(&mut self, sub: &SubDecl, entry: Option<PathElement>, written: Option<WrittenSub>) {
        let steps = [PathStep::Member(identifier(&sub.name))];
        let steps = steps.into_iter().chain(entry.map(PathStep::Element));
        let declarations = self.by_instance.entry(steps.collect()).or_default();
        declarations.push(written);
    }

    /// The declaration numbered `declaration` of those that write the
    /// instance at `steps`.
    pub(crate) fn get(&self, steps: &[PathStep], declaration: usize) -> Option<&WrittenSub> {
        self.by_instance.get(steps)?.get(declaration)?.as_ref()
    }
}

/// How a sub writes the arguments of its instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// `sub a : Wall { rho = 2 }`, with or without braces, or a keyed entry.
    Braces,
    /// `sub a = Wall(rho: 2)`.
    Call,
}

/// A sub's or a keyed entry's source text, split at its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrittenSub {
    form: Form,
    /// The text before the body, with no space at its end.
    before: String,
    /// What stands between that text and the body: the line's end and what
    /// follows it where a line comment ends that text, which would hold the
    /// body otherwise; else the one space braces are written after.
    gap: String,
    /// What the braces or the parentheses hold, as written; `None` for a sub
    /// written with no braces.
    body: Option<String>,
    /// The text after the body, with the space that leads it.
    after: String,
}

impl WrittenSub {
    /// The single sub `sub`, whose source text is `text`.
    fn of(sub: &SubDecl, text: &str) -> Option<Self> {
        let at = |span: SourceSpan| {
            (span.start - sub.span.start) as usize..(span.end - sub.span.start) as usize
        };
        let code = code_of(text);
        let type_arguments = sub.form.type_args();
        let typed = type_arguments.last().map_or(0, |last| at(last.span).end);
        let guard = sub.where_clause.as_ref().map(|guard| at(guard.span));
        let header = guard.clone().map_or(typed, |guard| guard.end);
        let tail = sub.pose_expr.as_ref().map_or(text.len(), |pose| {
            let before = &code[..at(pose.span).start];
            let before = before.trim_end_matches(|c: char| c.is_whitespace() || c == '(');
            before
                .strip_suffix("at")
                .unwrap_or_else(|| panic!("a pose is written after `at`: `{text}`"))
                .len()
        });
        match &sub.form {
            SubForm::Colon {
                body: Some(ColonBody::Members { .. }),
                ..
            } => {
                let open = header + code[header..tail].find('{')?;
                let close = code[..tail].rfind('}')?;
                Some(Self::split(Form::Braces, text, open, close))
            }
            SubForm::Colon { body: None, .. } => {
                let before = text[..tail].trim_end();
                let after = &text[before.len()..];
                let space = &after[..after.len() - after.trim_start().len()];
                Some(Self {
                    form: Form::Braces,
                    before: before.to_string(),
                    gap: gap(Form::Braces, before, space),
                    body: None,
                    after: after.trim_end().to_string(),
                })
            }
            SubForm::Instantiation { index: None, .. } => {
                let arguments = guard.map_or(tail, |guard| guard.start);
                let open = typed + code[typed..arguments].find('(')?;
                let close = code[..arguments].rfind(')')?;
                Some(Self::split(Form::Call, text, open, close))
            }
            SubForm::Colon {
                body: Some(ColonBody::Keyed(_)),
                ..
            }
            | SubForm::Instantiation { index: Some(_), .. }
            | SubForm::Collection { .. }
            | SubForm::Derived(_) => None,
        }
    }

    /// The keyed entry whose source text is `text`, `"key" => { … }`.
    fn of_entry(text: &str) -> WrittenSub {
        let code = code_of(text);
        let (Some(open), Some(close)) = (code.find('{'), code.rfind('}')) else {
            panic!("a keyed entry is written with braces: `{text}`");
        };
        Self::split(Form::Braces, text, open, close)
    }

    /// `text` split at the brackets at `open` and `close`.
    fn split(form: Form, text: &str, open: usize, close: usize) -> Self {
        let before = text[..open].trim_end();
        Self {
            form,
            before: before.to_string(),
            gap: gap(form, before, &text[before.len()..open]),
            body: Some(text[open + 1..close].to_string()),
            after: text[close + 1..].trim_end().to_string(),
        }
    }

    pub(crate) fn form(&self) -> Form {
        self.form
    }

    /// The sub as written, with `auto` written in it for each of `claims`,
    /// each a parameter's name or a path through subs (`leaf.t`). `None` for
    /// a path in a call, which takes none.
    pub(crate) fn claiming(&self, claims: &[&str]) -> Option<String> {
        let (open, close, assigned, between) = match self.form {
            Form::Braces => ("{ ", " }", " = ", BETWEEN),
            Form::Call => ("(", ")", ": ", ", "),
        };
        if self.form == Form::Call && claims.iter().any(|claim| claim.contains('.')) {
            return None;
        }
        let claims: Vec<String> = claims
            .iter()
            .map(|claim| format!("{claim}{assigned}auto"))
            .collect();
        let Self {
            before, gap, after, ..
        } = self;
        let held = self.body.as_deref().unwrap_or_default();
        let held_code = code_of(held);
        let written = held_code.trim_end().trim_end_matches(',').len();
        let inside = if held.trim().is_empty() {
            format!("{open}{}{close}", claims.join(between))
        } else if held.contains('\n') {
            on_lines_of_their_own(self.form, held, written, &claims)
        } else {
            let code = held[..written].trim();
            let comment = held[written..].trim_start_matches(',').trim();
            let space = if code.is_empty() || comment.is_empty() {
                ""
            } else {
                " "
            };
            let between_them = if code.is_empty() && self.form == Form::Call {
                " "
            } else {
                between
            };
            format!(
                "{open}{code}{space}{comment}{between_them}{}{close}",
                claims.join(between)
            )
        };
        Some(format!("{before}{gap}{inside}{after}"))
    }
}

/// What stands between `before`, the text before a body of the form `form`,
/// and the body, as [`WrittenSub::gap`] says; `space` is what the source has
/// there.
fn gap(form: Form, before: &str, space: &str) -> String {
    // What follows a line comment on its line is blank in the code.
    let in_a_comment = !code_of(&format!("{before}{{")).ends_with('{');
    match form {
        _ if in_a_comment && space.contains('\n') => space.to_string(),
        _ if in_a_comment => "\n".to_string(),
        Form::Braces => " ".to_string(),
        Form::Call => String::new(),
    }
}

/// The body `held`, written over several lines, with each of `claims` on a
/// line of its own after its last. `written` is where its code ends, before
/// any comment that follows it.
fn on_lines_of_their_own(form: Form, held: &str, written: usize, claims: &[String]) -> String {
    let (open, close, separator) = match form {
        Form::Braces => ("{", "}", ""),
        Form::Call => ("(", ")", ","),
    };
    let last = held.trim_end();
    let closing = &held[last.len()..];
    let indent = last.rfind('\n').map_or_else(
        || format!("{}    ", closing.trim_start_matches(['\r', '\n'])),
        |line| {
            last[line + 1..]
                .chars()
                .take_while(|c| c.is_whitespace())
                .collect()
        },
    );
    let code = &held[..written];
    let separator_after = if code.trim().is_empty() {
        ""
    } else {
        separator
    };
    let comment = last[written..].trim_start_matches(separator);
    let claims = claims.join(&format!("{separator}\n{indent}"));
    format!("{open}{code}{separator_after}{comment}\n{indent}{claims}{closing}{close}")
}

/// `text` with every comment blank and every string literal's text a quote
/// mark, byte for byte as long, so that a bracket or a word found in it is
/// the code's.
fn code_of(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut code = bytes.to_vec();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &text.as_bytes()[at..];
        let (length, blank) = if rest.starts_with(b"//") {
            let end = rest.iter().position(|byte| *byte == b'\n');
            (end.unwrap_or(rest.len()), b' ')
        } else if rest.starts_with(b"/*") {
            let end = rest.windows(2).skip(2).position(|pair| pair == b"*/");
            (end.map_or(rest.len(), |end| end + 4), b' ')
        } else if rest[0] == b'"' {
            (string_length(rest), b'"')
        } else {
            at += 1;
            continue;
        };
        code[at..at + length].fill(blank);
        at += length;
    }
    String::from_utf8(code).expect("each comment and string is replaced whole")
}

/// The bytes the string literal that begins `text` takes, its closing quote
/// included.
fn string_length(text: &[u8]) -> usize {
    let mut escaped = false;
    for (at, byte) in text.iter().enumerate().skip(1) {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'"' => return at + 1,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use reify_ast::{ColonBody, Declaration, MemberDecl, SubDecl, SubForm};
    use reify_core::ModulePath;

    use super::{Form, WrittenSub};
    use crate::affects_test_support::accepted;

    /// The definitions the subs of these tests are of, and `Host`, which
    /// writes `line`.
    fn host(line: &str) -> String {
        format!(
            "structure def Leaf {{ param t : Length = auto   param w : Length = 1mm\n\
                 constraint self.t >= 1mm }}\n\
             structure def Mid {{ param x : Length = 1mm   sub leaf : Leaf }}\n\
             trait Seal {{ param thickness : Length }}\n\
             structure def GasketSeal : Seal {{ param thickness : Length = 2mm }}\n\
             structure def Bearing<T: Seal> {{ param t : Length = auto\n\
                 constraint self.t >= 1mm }}\n\
             structure def Host {{\n\
                 param on : Bool = true\n\
                 let pose = frame3(point3(1mm, 0mm, 0mm), orient_identity())\n\
                 {line}\n\
             }}\n"
        )
    }

    /// The sub `Host` writes as `line`.
    fn parsed(source: &str) -> SubDecl {
        let parsed = reify_syntax::parse(source, ModulePath::single("main"));
        assert!(parsed.errors.is_empty(), "{:?}\n{source}", parsed.errors);
        parsed
            .declarations
            .into_iter()
            .find_map(|declaration| match declaration {
                Declaration::Structure(def) if def.name == "Host" => {
                    def.members.into_iter().find_map(|member| match member {
                        MemberDecl::Sub(sub) => Some(sub),
                        _ => None,
                    })
                }
                _ => None,
            })
            .expect("`Host` writes a sub")
    }

    fn written(line: &str) -> WrittenSub {
        let source = host(line);
        let sub = parsed(&source);
        let text = &source[sub.span.start as usize..sub.span.end as usize];
        WrittenSub::of(&sub, text).unwrap_or_else(|| panic!("`{line}` is one sub's"))
    }

    /// `line` with `claims` is `expected`, and `Host` compiles with it.
    fn assert_claims(line: &str, claims: &[&str], expected: &str) {
        assert_eq!(written(line).claiming(claims).as_deref(), Some(expected));
        accepted(&host(expected));
    }

    #[test]
    fn a_claim_is_added_to_the_braces_as_written() {
        for (line, claims, expected) in [
            (
                "sub m : Mid",
                ["leaf.t"].as_slice(),
                "sub m : Mid { leaf.t = auto }",
            ),
            (
                "sub a : Leaf { w = 2mm }",
                &["t"],
                "sub a : Leaf { w = 2mm   t = auto }",
            ),
            (
                "sub m : Mid { x = auto }",
                &["leaf.t"],
                "sub m : Mid { x = auto   leaf.t = auto }",
            ),
            (
                "sub a : Leaf {}",
                &["t", "w"],
                "sub a : Leaf { t = auto   w = auto }",
            ),
        ] {
            assert_claims(line, claims, expected);
        }
    }

    #[test]
    fn what_stands_around_the_body_is_kept() {
        for (line, claim, expected) in [
            (
                "sub m : Mid where on",
                "leaf.t",
                "sub m : Mid where on { leaf.t = auto }",
            ),
            (
                "sub m : Mid { x = 1mm } at pose",
                "leaf.t",
                "sub m : Mid { x = 1mm   leaf.t = auto } at pose",
            ),
            (
                "sub m : Mid at pose",
                "leaf.t",
                "sub m : Mid { leaf.t = auto } at pose",
            ),
            (
                "priv sub m : Mid",
                "leaf.t",
                "priv sub m : Mid { leaf.t = auto }",
            ),
            (
                "sub b : Bearing<GasketSeal>",
                "t",
                "sub b : Bearing<GasketSeal> { t = auto }",
            ),
            // A pose in parentheses, whose span leaves them out.
            (
                "sub m : Mid at (pose)",
                "leaf.t",
                "sub m : Mid { leaf.t = auto } at (pose)",
            ),
            (
                "sub m : Mid at ((pose))",
                "leaf.t",
                "sub m : Mid { leaf.t = auto } at ((pose))",
            ),
            (
                "sub m : Mid where (on) at /* ( */ (pose)",
                "leaf.t",
                "sub m : Mid where (on) { leaf.t = auto } at /* ( */ (pose)",
            ),
            (
                "sub m : Mid { x = 1mm } at (pose)",
                "leaf.t",
                "sub m : Mid { x = 1mm   leaf.t = auto } at (pose)",
            ),
        ] {
            assert_claims(line, &[claim], expected);
        }
    }

    /// A body over several lines keeps its text, its comments included, and
    /// each claim goes on a line of its own.
    #[test]
    fn a_body_over_several_lines_gets_a_line_more() {
        assert_claims(
            "sub a : Leaf {\n        w = 2mm  // not } the end\n    }",
            &["t"],
            "sub a : Leaf {\n        w = 2mm  // not } the end\n        t = auto\n    }",
        );
        assert_claims(
            "sub a = Leaf(\n        w: 2mm  // thin )\n    )",
            &["t"],
            "sub a = Leaf(\n        w: 2mm,  // thin )\n        t: auto\n    )",
        );
    }

    /// A line comment before the body or the `at` ends its line, so the body
    /// goes on the next, and one beside the body's code stays in it.
    #[test]
    fn a_comment_beside_the_body_is_kept_and_swallows_no_claim() {
        for (line, expected) in [
            (
                "sub a : Leaf  // the leaf\n    { w = 2mm }",
                "sub a : Leaf  // the leaf\n    { w = 2mm   t = auto }",
            ),
            (
                "sub a : Leaf // the \"leaf\n    {\n        w = 2mm\n    }",
                "sub a : Leaf // the \"leaf\n    {\n        w = 2mm\n        t = auto\n    }",
            ),
            (
                "sub a : Leaf // the leaf\n    at pose",
                "sub a : Leaf // the leaf\n    { t = auto }\n    at pose",
            ),
            (
                "sub a = Leaf // the leaf\n    (w: 2mm)",
                "sub a = Leaf // the leaf\n    (w: 2mm, t: auto)",
            ),
            (
                "sub a : Leaf { w = 2mm /* thin */ }",
                "sub a : Leaf { w = 2mm /* thin */   t = auto }",
            ),
            (
                "sub a : Leaf { /* as it is */ }",
                "sub a : Leaf { /* as it is */   t = auto }",
            ),
            (
                "sub a = Leaf(w: 2mm /* thin */)",
                "sub a = Leaf(w: 2mm /* thin */, t: auto)",
            ),
            (
                "sub a = Leaf(/* as it is */)",
                "sub a = Leaf(/* as it is */ t: auto)",
            ),
            (
                "sub a : Leaf /* // */ { w = 2mm }",
                "sub a : Leaf /* // */ { w = 2mm   t = auto }",
            ),
        ] {
            assert_claims(line, &["t"], expected);
        }
    }

    #[test]
    fn a_call_gets_an_argument_more() {
        for (line, expected) in [
            ("sub leaf = Leaf()", "sub leaf = Leaf(t: auto)"),
            (
                "sub leaf = Leaf(w: 2mm) where on",
                "sub leaf = Leaf(w: 2mm, t: auto) where on",
            ),
            (
                "sub leaf = Leaf(w: max(1mm, 2mm)) at pose",
                "sub leaf = Leaf(w: max(1mm, 2mm), t: auto) at pose",
            ),
            (
                "sub leaf = Leaf(w: 2mm) where (on) at ((pose))",
                "sub leaf = Leaf(w: 2mm, t: auto) where (on) at ((pose))",
            ),
        ] {
            assert_claims(line, &["t"], expected);
        }
    }

    /// A call takes no path, so it has no line for one.
    #[test]
    fn a_call_claims_nothing_by_path() {
        let call = written("sub m = Mid(x: 2mm)");
        assert_eq!(call.form(), Form::Call);
        assert_eq!(call.claiming(&["leaf.t"]), None);
        assert!(call.claiming(&["x"]).is_some());
    }

    #[test]
    fn a_keyed_entry_is_claimed_in_its_own_braces() {
        let line = "sub ks : Keyed<Leaf> { \"k\" => { w = 1mm } }";
        let source = host(line);
        let SubForm::Colon {
            body: Some(ColonBody::Keyed(entries)),
            ..
        } = parsed(&source).form
        else {
            panic!("`{line}` is a keyed sub");
        };
        let span = entries[0].span;
        let entry = WrittenSub::of_entry(&source[span.start as usize..span.end as usize]);
        let claimed = entry.claiming(&["t"]).expect("an entry has braces");
        assert_eq!(claimed, "\"k\" => { w = 1mm   t = auto }");
        accepted(&host(&format!("sub ks : Keyed<Leaf> {{ {claimed} }}")));
    }
}
