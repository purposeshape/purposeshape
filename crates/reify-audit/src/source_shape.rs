//! The source-shape vocabulary the structural detectors share: which `cfg`
//! attributes gate test-only code ([`CfgGate`], read through a named
//! [`TestRegionPolicy`]).
//!
//! Each detector names the policy it reads with rather than carrying a private
//! copy of the recogniser, so the one axis that genuinely varies between them,
//! which attribute shapes count as test-only, is a const each detector picks,
//! and every other rule is shared.
//!
//! Imports only the two leaf modules `scan_util` and `comment_lex`, so every
//! detector can import it without forming a module cycle.

use std::borrow::Cow;
use std::ops::Range;

/// What a line's leading `cfg` attribute says about the test build.
///
/// Produced by [`CfgGate::classify`]; consumed through a [`TestRegionPolicy`],
/// never by matching on a substring of the attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfgGate {
    /// The predicate negates something (`not(` anywhere in it): the gated item
    /// can be compiled into a production build.
    NotTest,
    /// Exactly the bare `test` predicate.
    Test,
    /// `any(..)` holding a bare `test` predicate.
    AnyWithTest,
    /// `all(..)` holding a bare `test` predicate.
    AllWithTest,
    /// No bare `test` predicate, but a `feature = "test…"` one.
    TestFeature,
    /// Any other attribute, and any line that does not open with a `cfg`
    /// attribute.
    Other,
}

impl CfgGate {
    /// Classify the LEADING attribute of `line` (leading whitespace is
    /// ignored): `#[cfg(P)]` or `#![cfg(P)]`, whitespace-insensitive inside
    /// `P`. Text after the attribute is ignored, so `#[cfg(test)] fn f() {}`
    /// classifies as [`CfgGate::Test`]. An attribute the line does not close is
    /// [`CfgGate::Other`].
    ///
    /// The verdicts are checked in variant order, so a negation wins over
    /// everything else and a bare `test` wins over a test-named feature.
    pub fn classify(line: &str) -> CfgGate {
        let Some(predicate) = cfg_predicate(line.trim_start()) else {
            return CfgGate::Other;
        };
        let p: String = predicate.chars().filter(|c| !c.is_whitespace()).collect();
        let bare_test = has_bare_test_predicate(&p);
        if p.contains("not(") {
            CfgGate::NotTest
        } else if p == "test" {
            CfgGate::Test
        } else if bare_test && p.starts_with("any(") {
            CfgGate::AnyWithTest
        } else if bare_test && p.starts_with("all(") {
            CfgGate::AllWithTest
        } else if !bare_test && p.contains("feature=\"test") {
            CfgGate::TestFeature
        } else {
            CfgGate::Other
        }
    }
}

/// The predicate text `P` of a leading `#[cfg(P)]` / `#![cfg(P)]`, or `None`
/// when `trimmed` does not open with one the line closes. Parentheses inside a
/// quoted feature name do not count towards the balance.
fn cfg_predicate(trimmed: &str) -> Option<&str> {
    let rest = trimmed
        .strip_prefix("#[cfg(")
        .or_else(|| trimmed.strip_prefix("#![cfg("))?;
    let bytes = rest.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'"' => in_string = !in_string,
            _ if in_string => {}
            b'(' => depth += 1,
            b')' if depth == 0 => {
                return rest[i + 1..].trim_start().starts_with(']').then(|| &rest[..i]);
            }
            b')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// `true` when `predicate` contains the `test` cfg predicate as a whole token.
///
/// The neighbour test is what separates the bare predicate in
/// `any(test, feature = "test-support")` from the `test` inside the feature
/// NAME beside it: matching the substring alone would treat every
/// `feature = "test-*"` gate as test-only.
fn has_bare_test_predicate(predicate: &str) -> bool {
    let bytes = predicate.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = predicate[from..].find("test") {
        let at = from + rel;
        let end = at + "test".len();
        let before = at.checked_sub(1).map(|i| bytes[i]);
        let after = bytes.get(end).copied();
        if !is_predicate_glue(before) && !is_predicate_glue(after) {
            return true;
        }
        from = end;
    }
    false
}

/// Bytes that make an adjacent `test` part of a LARGER token: an identifier
/// character, a `-` (`feature = "test-support"`) or a quote (`feature = "test"`,
/// a feature name rather than the cfg predicate).
fn is_predicate_glue(b: Option<u8>) -> bool {
    matches!(b, Some(c) if c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'"')
}

/// Which [`CfgGate`] verdicts a detector treats as gating test-only code.
///
/// Every policy rejects [`CfgGate::NotTest`]: a negated predicate describes
/// the production build, and reading its body as test code would blind a
/// detector to exactly the code it governs. The rejection is of the whole
/// `not(`-bearing family, not only `not(test)`: a body reachable when `test`
/// is off (`any(test, not(feature = "x"))`, `not(feature = "test-fixtures")`)
/// is a production body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestRegionPolicy {
    admitted: &'static [CfgGate],
}

impl TestRegionPolicy {
    /// `true` when `gate` marks test-only code under this policy.
    pub fn admits(self, gate: CfgGate) -> bool {
        self.admitted.contains(&gate)
    }
}

/// Only the bare `test` predicate gates test code. Used by PDOCCOVER and by
/// jcodemunch's declaration suppression.
///
/// PDOCCOVER is deliberately narrow: a broader match would blank a production
/// `*_NAMES` registry that sits behind an ordinary feature gate. For
/// jcodemunch's suppression this is exactly the set its `cfg(test)` substring
/// test matched on every live attribute line, so adopting it changes no
/// output, while a broader policy would newly suppress symbols under
/// `any(test, feature = …)` gates with no finding behind the change.
pub const TEST_ONLY_STRICT: TestRegionPolicy = TestRegionPolicy {
    admitted: &[CfgGate::Test],
};

/// The bare `test` predicate, or `any(..)` holding one. Used by PDIAG, whose
/// skip removes diagnostic sites from the codes-mandatory census, so
/// UNDER-skipping is the safe direction: an unskipped site is merely counted
/// into the baseline.
///
/// - `all(test, …)` is excluded. Zero such blocks in the tree contain a
///   `Diagnostic::{error,warning}` constructor, so admitting it would buy
///   nothing.
/// - `feature = "test…"` is excluded: a feature-gated body can be present in a
///   production build. The tree carries 44 `#[cfg(feature = "test-fixtures")]`
///   gates (measured 2026-12-13; PDIAG's own doc had said 38).
pub const TEST_OR_ANY_TEST: TestRegionPolicy = TestRegionPolicy {
    admitted: &[CfgGate::Test, CfgGate::AnyWithTest],
};

/// Every unnegated shape that names `test`: the bare predicate, `any(..)` or
/// `all(..)` holding it, and a `feature = "test…"` gate. Used by P2, which
/// suppresses stub markers in test scaffolding; there a test-feature gate
/// marks fixture code, and a missed production stub is what the negation
/// rejection guards against.
pub const TEST_OR_TEST_FEATURE: TestRegionPolicy = TestRegionPolicy {
    admitted: &[
        CfgGate::Test,
        CfgGate::AnyWithTest,
        CfgGate::AllWithTest,
        CfgGate::TestFeature,
    ],
};

/// The comment grammar a source file is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentSyntax {
    /// `//` line comments and nesting `/* */` blocks: Rust, Reify `.ri`, TS.
    Slash,
    /// `#` line comments, no blocks: shell, Python, TOML, YAML.
    Hash,
}

impl CommentSyntax {
    /// The syntax `path`'s extension is written in, or `None` when unknown.
    pub fn for_path(_path: &str) -> Option<CommentSyntax> {
        None
    }
}

/// A file split into per-line code and comment views.
pub struct CodeView<'a> {
    lines: Vec<CodeLine<'a>>,
}

impl<'a> CodeView<'a> {
    /// Lex `content` under `syntax`.
    pub fn new(_content: &'a str, _syntax: CommentSyntax) -> CodeView<'a> {
        CodeView { lines: Vec::new() }
    }

    /// One [`CodeLine`] per line of the content.
    pub fn lines(&self) -> &[CodeLine<'a>] {
        &self.lines
    }
}

/// One line of a [`CodeView`].
pub struct CodeLine<'a> {
    code: Cow<'a, str>,
    comment: Cow<'a, str>,
}

impl<'a> CodeLine<'a> {
    /// The line's code.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// The line's comment text.
    pub fn comment(&self) -> &str {
        &self.comment
    }

    /// The line's code with literals blanked.
    pub fn blanked(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.code)
    }
}

/// Which text of a line [`test_regions`] counts braces and `;` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BraceMode {
    /// The raw line.
    LineGranular,
    /// The line's code with literals blanked.
    LiteralAware,
}

/// The line ranges of `content` that lie in test-only items under `policy`.
pub fn test_regions(_content: &str, _policy: TestRegionPolicy, _mode: BraceMode) -> Vec<Range<usize>> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B9's shared attribute corpus, one row per shape, with the verdict
    /// [`CfgGate::classify`] owes it.
    const ATTRIBUTE_CORPUS: &[(&str, CfgGate)] = &[
        ("#[cfg(test)]", CfgGate::Test),
        ("#![cfg(test)]", CfgGate::Test),
        ("#[cfg( test )]", CfgGate::Test),
        ("#[cfg(any(test, feature = \"test-support\"))]", CfgGate::AnyWithTest),
        ("#[cfg(any(debug_assertions, test))]", CfgGate::AnyWithTest),
        ("#[cfg(all(test, unix))]", CfgGate::AllWithTest),
        ("#[cfg(feature = \"test-fixtures\")]", CfgGate::TestFeature),
        ("#[cfg(feature=\"testing\")]", CfgGate::TestFeature),
        ("#[cfg(not(test))]", CfgGate::NotTest),
        ("#[cfg(not(feature = \"test-fixtures\"))]", CfgGate::NotTest),
        ("#[cfg(any(not(test), feature = \"x\"))]", CfgGate::NotTest),
        (
            "#[cfg(not(any(test, feature = \"test-instrumentation\")))]",
            CfgGate::NotTest,
        ),
        ("#[cfg(feature = \"fastest\")]", CfgGate::Other),
        ("#[cfg_attr(test, allow(x))]", CfgGate::Other),
        ("#[allow(dead_code)]", CfgGate::Other),
        ("#[cfg(test)] fn f() {}", CfgGate::Test),
        ("let gated = cfg!(test);", CfgGate::Other),
    ];

    /// Assert `policy` admits exactly the corpus rows listed in `admitted`,
    /// so every row carries a verdict and a listed row the corpus lacks is
    /// caught too.
    fn assert_verdicts(policy: TestRegionPolicy, admitted: &[&str]) {
        for line in admitted {
            assert!(
                ATTRIBUTE_CORPUS.iter().any(|(row, _)| row == line),
                "{line:?} is not a corpus row"
            );
        }
        for (line, _) in ATTRIBUTE_CORPUS {
            assert_eq!(
                policy.admits(CfgGate::classify(line)),
                admitted.contains(line),
                "{policy:?} verdict on {line:?}"
            );
        }
    }

    #[test]
    fn classify_gives_each_corpus_row_its_verdict() {
        for (line, gate) in ATTRIBUTE_CORPUS {
            assert_eq!(CfgGate::classify(line), *gate, "{line:?}");
        }
    }

    #[test]
    fn test_only_strict_admits_only_the_bare_test_predicate() {
        assert_verdicts(
            TEST_ONLY_STRICT,
            &[
                "#[cfg(test)]",
                "#![cfg(test)]",
                "#[cfg( test )]",
                "#[cfg(test)] fn f() {}",
            ],
        );
    }

    #[test]
    fn test_or_any_test_admits_an_any_with_a_bare_test_too() {
        assert_verdicts(
            TEST_OR_ANY_TEST,
            &[
                "#[cfg(test)]",
                "#![cfg(test)]",
                "#[cfg( test )]",
                "#[cfg(any(test, feature = \"test-support\"))]",
                "#[cfg(any(debug_assertions, test))]",
                "#[cfg(test)] fn f() {}",
            ],
        );
    }

    #[test]
    fn test_or_test_feature_admits_every_unnegated_test_shape() {
        assert_verdicts(
            TEST_OR_TEST_FEATURE,
            &[
                "#[cfg(test)]",
                "#![cfg(test)]",
                "#[cfg( test )]",
                "#[cfg(any(test, feature = \"test-support\"))]",
                "#[cfg(any(debug_assertions, test))]",
                "#[cfg(all(test, unix))]",
                "#[cfg(feature = \"test-fixtures\")]",
                "#[cfg(feature=\"testing\")]",
                "#[cfg(test)] fn f() {}",
            ],
        );
    }
    // -- CommentSyntax ------------------------------------------------------

    #[test]
    fn comment_syntax_follows_the_extension() {
        for path in ["crates/x/src/a.rs", "lib/a.ri", "gui/src/a.ts", "gui/src/A.tsx"] {
            assert_eq!(CommentSyntax::for_path(path), Some(CommentSyntax::Slash), "{path}");
        }
        for path in ["scripts/a.sh", "scripts/a.py", "Cargo.toml", "a/b.yaml", "c.yml"] {
            assert_eq!(CommentSyntax::for_path(path), Some(CommentSyntax::Hash), "{path}");
        }
        assert_eq!(CommentSyntax::for_path("docs/a.md"), None);
        assert_eq!(CommentSyntax::for_path("Makefile"), None);
    }

    // -- CodeView -----------------------------------------------------------

    /// `(code, comment)` per line of `content` under `syntax`, after checking
    /// the view has exactly one entry per line.
    fn views(content: &str, syntax: CommentSyntax) -> Vec<(String, String)> {
        let view = CodeView::new(content, syntax);
        assert_eq!(view.lines().len(), content.lines().count(), "one entry per line");
        view.lines()
            .iter()
            .map(|l| (l.code().to_string(), l.comment().to_string()))
            .collect()
    }

    fn pair(code: &str, comment: &str) -> (String, String) {
        (code.to_string(), comment.to_string())
    }

    /// The code view must BORROW the common, comment-free line: it runs over
    /// ~200k lines of compiler and stdlib source in PDOCCOVER's
    /// fabrication lane, so a per-line allocation there is pure waste. The
    /// borrow is observed as the code sharing the line's own bytes.
    #[test]
    fn code_borrows_a_line_with_nothing_to_strip() {
        let content = [
            "    \"is_watertight\",",
            "pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[",
            "",
            "    let msg = \"unresolved unit: {} — see §3\";",
            "    let escaped = \"a\\\"b\";",
            "let x = 1; // a tail is one span too",
        ]
        .join("\n");
        let view = CodeView::new(&content, CommentSyntax::Slash);
        assert_eq!(view.lines().len(), content.lines().count());
        for (raw, line) in content.lines().zip(view.lines()) {
            assert!(raw.starts_with(line.code()), "{raw:?}");
            assert_eq!(
                line.code().as_ptr(),
                raw.as_ptr(),
                "{raw:?} must be borrowed, not copied"
            );
        }
        assert_eq!(view.lines()[0].code(), content.lines().next().unwrap());
    }

    #[test]
    fn slash_code_drops_block_and_line_comments() {
        assert_eq!(
            views("\"a\", /* \"phantom\" */ \"b\",", CommentSyntax::Slash),
            vec![pair("\"a\",   \"b\",", "/* \"phantom\" */")]
        );
        assert_eq!(
            views("let x = 1; // note", CommentSyntax::Slash),
            vec![pair("let x = 1; ", "// note")]
        );
        assert_eq!(
            views("    /// doc", CommentSyntax::Slash),
            vec![pair("    ", "/// doc")]
        );
    }

    /// An OPEN block is stripped even on a line with no `/` in it.
    #[test]
    fn slash_code_carries_an_open_block_across_lines() {
        assert_eq!(
            views("/* opened\nstill inside the comment\nx */ y", CommentSyntax::Slash),
            vec![
                pair("", "/* opened"),
                pair("", "still inside the comment"),
                pair(" y", "x */"),
            ]
        );
    }

    /// A `'"'` char literal must not open a phantom string that hides the
    /// real comment after it.
    #[test]
    fn slash_code_is_char_literal_aware() {
        assert_eq!(
            views("let q = '\"'; /* \"phantom\" */ \"b\",", CommentSyntax::Slash),
            vec![pair("let q = '\"';   \"b\",", "/* \"phantom\" */")]
        );
        assert_eq!(
            views("    '\"' => \"x\", // renamed from \"y\"", CommentSyntax::Slash),
            vec![pair("    '\"' => \"x\", ", "// renamed from \"y\"")]
        );
    }

    /// The blanked view keeps literal CONTENTS out of brace counting and
    /// keeps every byte offset.
    #[test]
    fn blanked_view_replaces_literals_with_spaces() {
        let line = "let msg = \"unknown: {}\"; let c = '{'; x";
        let view = CodeView::new(line, CommentSyntax::Slash);
        let blanked = view.lines()[0].blanked();
        assert_eq!(blanked.len(), line.len());
        assert_eq!(blanked, "let msg =              ; let c =    ; x");
        assert_eq!(view.lines()[0].code(), line, "the code view keeps literal contents");
        let lifetime = "fn f<'a>(x: &'a str) { y }";
        let view = CodeView::new(lifetime, CommentSyntax::Slash);
        assert_eq!(view.lines()[0].blanked(), lifetime, "a lifetime is no literal");
    }

    #[test]
    fn hash_code_drops_a_hash_comment() {
        assert_eq!(
            views("x = 1  # c", CommentSyntax::Hash),
            vec![pair("x = 1  ", "# c")]
        );
        assert_eq!(
            views("#!/usr/bin/env bash", CommentSyntax::Hash),
            vec![pair("", "#!/usr/bin/env bash")]
        );
        assert_eq!(
            views("echo 'it # is'  # real", CommentSyntax::Hash),
            vec![pair("echo 'it # is'  ", "# real")]
        );
    }

    #[test]
    fn hash_inside_a_string_or_a_word_is_code() {
        for line in ["echo \"a#b\"", "n=${#arr[@]}", "echo \"a # b\""] {
            assert_eq!(views(line, CommentSyntax::Hash), vec![pair(line, "")], "{line:?}");
        }
    }

    #[test]
    fn hash_blanked_view_blanks_quoted_strings() {
        let line = "echo \"{\" '}' {";
        let view = CodeView::new(line, CommentSyntax::Hash);
        assert_eq!(view.lines()[0].blanked(), "echo         {");
    }

    // -- test_regions -------------------------------------------------------

    /// `test_regions` over `lines` in BOTH brace modes, asserting they agree.
    fn regions(lines: &[&str], policy: TestRegionPolicy) -> Vec<Range<usize>> {
        let content = lines.join("\n");
        let granular = test_regions(&content, policy, BraceMode::LineGranular);
        let aware = test_regions(&content, policy, BraceMode::LiteralAware);
        assert_eq!(granular, aware, "the brace modes disagree on {lines:?}");
        granular
    }

    #[test]
    fn a_region_spans_the_block_from_its_open_line_to_its_close_line() {
        let src = ["#[cfg(test)]", "mod tests {", "    fn t() {}", "}", "fn prod() {}"];
        assert_eq!(regions(&src, TEST_ONLY_STRICT), vec![1..4]);
    }

    #[test]
    fn a_one_line_item_is_a_one_line_region() {
        let src = ["fn prod() {}", "#[cfg(test)] fn f() {}", "fn prod2() {}"];
        assert_eq!(regions(&src, TEST_ONLY_STRICT), vec![1..2]);
    }

    /// A blockless item cancels the pending region; without that, the next
    /// unrelated brace below would open a bogus one.
    #[test]
    fn a_semicolon_before_any_brace_cancels_the_pending_region() {
        let src = [
            "#[cfg(test)] use x;",
            "mod m {",
            "}",
            "#[cfg(test)]",
            "use crate::fixtures::Thing;",
            "fn prod() {",
            "}",
            "#[cfg(test)]",
            "mod t {",
            "}",
        ];
        assert_eq!(regions(&src, TEST_ONLY_STRICT), vec![8..10]);
    }

    #[test]
    fn a_comment_line_keeps_the_region_pending() {
        let src = ["#[cfg(test)]", "// note { ; }", "/* c; { */", "mod t {", "}"];
        assert_eq!(regions(&src, TEST_ONLY_STRICT), vec![3..5]);
    }

    #[test]
    fn a_multi_line_signature_stays_pending_until_its_brace() {
        let src = ["#[cfg(test)]", "fn helper(", "    a: u32,", ") -> u32 {", "    a", "}"];
        assert_eq!(regions(&src, TEST_ONLY_STRICT), vec![3..6]);
    }

    #[test]
    fn an_allman_brace_opens_the_region() {
        let src = ["#[cfg(test)]", "mod m", "{", "    fn t() {}", "}", "fn prod() {}"];
        assert_eq!(regions(&src, TEST_ONLY_STRICT), vec![2..5]);
    }

    #[test]
    fn nested_braces_do_not_end_the_region_early() {
        let src = [
            "fn prod() {",
            "    #[cfg(test)]",
            "    mod tests {",
            "        fn a() {",
            "            if x { y }",
            "        }",
            "    }",
            "}",
        ];
        assert_eq!(regions(&src, TEST_ONLY_STRICT), vec![2..7]);
    }

    #[test]
    fn an_unbalanced_region_runs_to_eof() {
        let src = ["#[cfg(test)]", "mod tests {", "    fn t() {"];
        assert_eq!(regions(&src, TEST_ONLY_STRICT), vec![1..3]);
        let stray = ["}", "}", "#[cfg(test)]", "mod t {", "}", "fn prod() {}"];
        assert_eq!(regions(&stray, TEST_ONLY_STRICT), vec![3..5], "depth floors at zero");
    }

    #[test]
    fn the_policy_decides_which_attributes_open_a_region() {
        let src = ["#[cfg(any(test, feature = \"x\"))]", "mod m {", "}"];
        assert_eq!(regions(&src, TEST_OR_ANY_TEST), vec![1..3]);
        assert!(regions(&src, TEST_ONLY_STRICT).is_empty());
        let negated = ["#[cfg(not(test))]", "mod m {", "}"];
        assert!(regions(&negated, TEST_OR_TEST_FEATURE).is_empty());
    }

    /// The one axis the modes differ on: LineGranular counts a brace inside a
    /// string literal, LiteralAware does not.
    #[test]
    fn a_brace_in_a_literal_moves_depth_only_when_line_granular() {
        let content = [
            "#[cfg(test)]",
            "mod tests {",
            "    const S: &str = \"{\";",
            "    fn t() {}",
            "}",
            "fn prod() {}",
        ]
        .join("\n");
        assert_eq!(
            test_regions(&content, TEST_ONLY_STRICT, BraceMode::LiteralAware),
            vec![1..5]
        );
        assert_eq!(
            test_regions(&content, TEST_ONLY_STRICT, BraceMode::LineGranular),
            vec![1..6]
        );
    }
}
