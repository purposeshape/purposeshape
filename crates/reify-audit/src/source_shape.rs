//! The source-shape vocabulary the structural detectors share, so each reads
//! source through one recogniser instead of a private copy:
//!
//! - which `cfg` attributes gate test-only code (`CfgGate`, read through a
//!   named `TestRegionPolicy`), and the lines such items span
//!   (`test_line_mask`);
//! - a line's code and comment views under its file's comment syntax
//!   (`CodeView`, `CommentSyntax`);
//! - the G-allow marker grammar and where a marker must sit (`g_allow_body`,
//!   `leading_block`, `g_allow_marker_for`);
//! - a `dead_code`-allowing attribute (`allow_dead_code_attr`), test paths
//!   (`is_test_path`), and whether a file declares an item (`declares_item`).
//!
//! The one axis that genuinely varies between detectors, which attribute
//! shapes count as test-only, is a policy const each detector names; every
//! other rule is shared.
//!
//! Its production code imports only the leaf module `comment_lex`, so every
//! detector can import it without forming a module cycle; its tests also read
//! the leaf `scan_util::allow_marker_body` for the divergence pin.

use std::borrow::Cow;
use std::ops::Range;

use crate::comment_lex::{BlockDepth, lex_line, literal_len};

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
/// when `trimmed` does not open with one the line closes.
fn cfg_predicate(trimmed: &str) -> Option<&str> {
    attribute_call(trimmed)
        .filter(|attr| attr.name == "cfg")
        .map(|attr| attr.args)
}

/// A line's leading `#[name(args)]` or `#![name(args)]` attribute.
struct AttributeCall<'a> {
    /// `true` for the inner form `#![…]`.
    inner: bool,
    name: &'a str,
    /// The text between the call's own parentheses.
    args: &'a str,
    /// Everything after the attribute's closing `]`, verbatim.
    tail: &'a str,
}

/// Parse the attribute `trimmed` (a `trim_start`ed line) opens with, or
/// `None` when it opens with none the line closes. Parentheses inside a
/// quoted string do not count towards the balance.
fn attribute_call(trimmed: &str) -> Option<AttributeCall<'_>> {
    let (inner, rest) = match trimmed.strip_prefix("#![") {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix("#[")?),
    };
    let name_end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
    let (name, rest) = rest.split_at(name_end);
    let rest = rest.strip_prefix('(').filter(|_| !name.is_empty())?;
    let close = closing_paren(rest)?;
    let tail = rest[close + 1..].trim_start().strip_prefix(']')?;
    Some(AttributeCall {
        inner,
        name,
        args: &rest[..close],
        tail,
    })
}

/// Byte offset of the `)` closing a group whose `(` sits just before `text`,
/// skipping parentheses inside `"…"` strings.
fn closing_paren(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    for (i, b) in text.bytes().enumerate() {
        match b {
            b'"' => in_string = !in_string,
            _ if in_string => {}
            b'(' => depth += 1,
            b')' if depth == 0 => return Some(i),
            b')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// `args` split at its top-level commas (none inside a nested group or a
/// string), each item untrimmed.
fn top_level_items(args: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut start = 0;
    for (i, b) in args.bytes().enumerate() {
        match b {
            b'"' => in_string = !in_string,
            _ if in_string => {}
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                items.push(&args[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    items.push(&args[start..]);
    items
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
/// `*_NAMES` registry that sits behind an ordinary feature gate. jcodemunch's
/// suppression is narrow for the same reason: an `any(test, feature = …)`
/// symbol is built whenever the feature is on, so suppressing it would hide
/// code a production build can carry.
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
///   gates (measured 2026-12-13).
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
    /// Lexed by `comment_lex::lex_line`, so every view built on it agrees
    /// with PDIAG's comment mask on where literals and blocks end.
    Slash,
    /// `#` line comments and no blocks: shell, Python, TOML, YAML. A `#`
    /// starts a comment at the line start or after whitespace, outside a
    /// `'…'` / `"…"` string; `${#arr[@]}`, `"a#b"` and `$#` stay code.
    ///
    /// That is the shell and YAML rule. Python and TOML also open a comment
    /// at a `#` glued to code (`x=1#c`), and Python escapes quotes inside
    /// `'…'` too; this leader reads neither, so a `.py` or `.toml` line of
    /// either shape lexes differently here than in its own language.
    Hash,
}

impl CommentSyntax {
    /// The syntax `path`'s extension is written in, or `None` for an
    /// extension neither grammar covers.
    pub fn for_path(path: &str) -> Option<CommentSyntax> {
        let file = path.rsplit('/').next().unwrap_or(path);
        match file.rsplit_once('.')?.1 {
            "rs" | "ri" | "ts" | "tsx" => Some(CommentSyntax::Slash),
            "sh" | "py" | "toml" | "yaml" | "yml" => Some(CommentSyntax::Hash),
            _ => None,
        }
    }

    /// Byte length of the literal starting at `bytes[at]` under this syntax,
    /// or `None` when none starts there.
    fn literal_len(self, bytes: &[u8], at: usize) -> Option<usize> {
        match self {
            CommentSyntax::Slash => literal_len(bytes, at),
            CommentSyntax::Hash => hash_literal_len(bytes, at),
        }
    }
}

/// Byte length of the quoted string starting at `bytes[at]` in a `#`-comment
/// language, closing quote included. A backslash escapes the next byte only
/// inside `"…"`. A string the line does not close runs to the line end, so no
/// string state carries across lines.
fn hash_literal_len(bytes: &[u8], at: usize) -> Option<usize> {
    let quote = *bytes.get(at).filter(|b| matches!(b, b'"' | b'\''))?;
    let mut i = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if quote == b'"' => i += 2,
            b if b == quote => return Some(i + 1 - at),
            _ => i += 1,
        }
    }
    Some(bytes.len() - at)
}

/// A file split into per-line code and comment views, one [`CodeLine`] per
/// line of the content in order.
pub struct CodeView<'a> {
    lines: Vec<CodeLine<'a>>,
}

impl<'a> CodeView<'a> {
    /// Lex `content` under `syntax`. Block-comment depth carries across lines;
    /// string state never does.
    pub fn new(content: &'a str, syntax: CommentSyntax) -> CodeView<'a> {
        let lines = match syntax {
            CommentSyntax::Slash => {
                let mut depth = BlockDepth::default();
                content
                    .lines()
                    .map(|line| {
                        let mut split = SplitLine::default();
                        let mut code_end = 0;
                        depth = lex_line(line, depth, |code| {
                            split.comment_span(&line[code_end..code.start]);
                            code_end = code.end;
                            split.code_span(&line[code]);
                        });
                        split.comment_span(&line[code_end..]);
                        split.finish(line, syntax)
                    })
                    .collect()
            }
            CommentSyntax::Hash => content
                .lines()
                .map(|line| {
                    let at = hash_comment_start(line).unwrap_or(line.len());
                    let mut split = SplitLine::default();
                    split.code_span(&line[..at]);
                    split.comment_span(&line[at..]);
                    split.finish(line, syntax)
                })
                .collect(),
        };
        CodeView { lines }
    }

    /// One [`CodeLine`] per line of the content.
    pub fn lines(&self) -> &[CodeLine<'a>] {
        &self.lines
    }
}

/// Byte offset of the `#` that starts `line`'s comment, if any.
fn hash_comment_start(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(len) = hash_literal_len(bytes, i) {
            i += len;
        } else if bytes[i] == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            return Some(i);
        } else {
            i += 1;
        }
    }
    None
}

/// The code and comment spans of one line, accumulated in order.
#[derive(Default)]
struct SplitLine<'a> {
    code: Option<Cow<'a, str>>,
    comment: Option<Cow<'a, str>>,
}

impl<'a> SplitLine<'a> {
    fn code_span(&mut self, text: &'a str) {
        join(&mut self.code, text);
    }

    fn comment_span(&mut self, text: &'a str) {
        join(&mut self.comment, text);
    }

    /// The [`CodeLine`] for `line`, whose spans were accumulated; an absent
    /// view is the empty slice at the line's own start.
    fn finish(self, line: &'a str, syntax: CommentSyntax) -> CodeLine<'a> {
        CodeLine {
            raw: line,
            code: self.code.unwrap_or(Cow::Borrowed(&line[..0])),
            comment: self.comment.unwrap_or(Cow::Borrowed(&line[..0])),
            syntax,
        }
    }
}

/// Append `text` to `acc`, joining with one space; a single span stays
/// borrowed, so only a line with two or more spans allocates.
fn join<'a>(acc: &mut Option<Cow<'a, str>>, text: &'a str) {
    if text.is_empty() {
        return;
    }
    *acc = Some(match acc.take() {
        None => Cow::Borrowed(text),
        Some(joined) => Cow::Owned(joined.into_owned() + " " + text),
    });
}

/// One line of a [`CodeView`].
pub struct CodeLine<'a> {
    /// The line itself, verbatim.
    raw: &'a str,
    code: Cow<'a, str>,
    comment: Cow<'a, str>,
    syntax: CommentSyntax,
}

impl<'a> CodeLine<'a> {
    /// The line's code: every comment span removed and the remaining spans
    /// joined by one space. Literal CONTENTS are kept, because a consumer
    /// harvesting quoted names needs them. Borrowed when the line has at most
    /// one code span.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// The line's comment text: the non-code spans, delimiters included,
    /// joined by one space; empty when the line has none.
    // G-allow: consumed by PLINECITE's comment-leader reader, owned by task #8822, which reads each line cite's comment text through it
    pub fn comment(&self) -> &str {
        &self.comment
    }

    /// [`CodeLine::code`] with every string and char literal replaced by
    /// spaces, byte offsets preserved, so a `{` inside `"unknown: {}"` cannot
    /// move a brace count. Borrowed when the code holds no literal.
    fn blanked(&self) -> Cow<'_, str> {
        let code: &str = &self.code;
        if !code.contains(['"', '\'']) {
            return Cow::Borrowed(code);
        }
        let bytes = code.as_bytes();
        let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            match self.syntax.literal_len(bytes, i) {
                Some(len) => {
                    out.resize(out.len() + len, b' ');
                    i += len;
                }
                None => {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
        }
        Cow::Owned(String::from_utf8_lossy(&out).into_owned())
    }
}

/// Which text of a line [`test_line_mask`] counts `{`, `}` and `;` on. This
/// is the one axis the region trackers differ on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BraceMode {
    /// The raw line: a brace in a literal or a trailing comment counts.
    /// PDIAG's long-standing behaviour.
    LineGranular,
    /// The line's [`CodeLine::code`] with every string and char literal
    /// blanked to spaces. PDOCCOVER's long-standing behaviour.
    LiteralAware,
}

/// The one brace-block rule [`test_regions`] and [`declares_item`] share.
///
/// - A header line ARMS a block with a tag, but only while no block is
///   pending or active: tracked blocks never nest.
/// - The first fed line, the header's own included, holding a `{` enters the
///   block at the depth before that line; one holding a `;` and no `{` first
///   cancels it, because a blockless item (`#[cfg(test)] use x;`) would
///   otherwise capture the next unrelated brace below it.
/// - Depth saturates at zero; the block ends on the line where depth returns
///   to the depth it entered at, and a file that never balances leaves it
///   open at EOF.
struct BlockTracker<T> {
    depth: usize,
    pending: Option<T>,
    active: Option<ActiveBlock<T>>,
}

#[derive(Clone, Copy)]
struct ActiveBlock<T> {
    tag: T,
    /// The depth the block entered at.
    base: usize,
    first_line: usize,
}

/// Where one line fed to a [`BlockTracker`] sits.
enum Placement<T> {
    /// Outside any block, including while one is only pending.
    Outside,
    /// Inside the block tagged `tag`, which opened on `first_line`; `closes`
    /// when this line ends it.
    Inside {
        tag: T,
        first_line: usize,
        closes: bool,
    },
}

impl<T: Copy> BlockTracker<T> {
    fn new() -> Self {
        BlockTracker {
            depth: 0,
            pending: None,
            active: None,
        }
    }

    /// Arm a block tagged `tag`; ignored while one is pending or active.
    fn arm(&mut self, tag: T) {
        if self.pending.is_none() && self.active.is_none() {
            self.pending = Some(tag);
        }
    }

    /// Feed line `index`, whose braces and `;` are counted on `counted`.
    fn feed(&mut self, index: usize, counted: &str) -> Placement<T> {
        if let Some(tag) = self.pending {
            if counted.contains('{') {
                self.pending = None;
                self.active = Some(ActiveBlock {
                    tag,
                    base: self.depth,
                    first_line: index,
                });
            } else if counted.contains(';') {
                self.pending = None;
            }
        }
        let opens = counted.bytes().filter(|&b| b == b'{').count();
        let closes = counted.bytes().filter(|&b| b == b'}').count();
        self.depth = self.depth.saturating_add(opens).saturating_sub(closes);
        let Some(block) = self.active else {
            return Placement::Outside;
        };
        let closes = self.depth <= block.base;
        if closes {
            self.active = None;
        }
        Placement::Inside {
            tag: block.tag,
            first_line: block.first_line,
            closes,
        }
    }

    /// The first line of the block still open after the last fed line.
    fn open_block(&self) -> Option<usize> {
        self.active.map(|block| block.first_line)
    }
}

/// Per line of the Rust source `view` lexes (a [`CommentSyntax::Slash`]
/// view), whether it lies inside a test-only item under `policy`: from the
/// line that opens the item's block to the line that closes it, both
/// included.
///
/// A line whose [`CodeLine::code`] is blank (a comment or empty line) is
/// invisible, so `#[cfg(test)]` / `// note` / `mod tests {` still arms
/// correctly. An attribute `policy` admits arms a pending region, entered at
/// the first later `{` and cancelled by a `;` before one, so a blockless
/// `#[cfg(test)] use x;` marks nothing. A file that never balances runs the
/// region to EOF, the terminating direction.
pub fn test_line_mask(view: &CodeView<'_>, policy: TestRegionPolicy, mode: BraceMode) -> Vec<bool> {
    let mut in_test = vec![false; view.lines().len()];
    for region in test_regions(view, policy, mode) {
        in_test[region].fill(true);
    }
    in_test
}

/// [`test_line_mask`] as half-open, 0-based line ranges: every non-blank
/// line is fed to one [`BlockTracker`], which an attribute `policy` admits
/// arms.
fn test_regions(
    view: &CodeView<'_>,
    policy: TestRegionPolicy,
    mode: BraceMode,
) -> Vec<Range<usize>> {
    let mut regions = Vec::new();
    let mut tracker = BlockTracker::new();
    for (i, line) in view.lines().iter().enumerate() {
        if line.code().trim().is_empty() {
            continue;
        }
        let counted = match mode {
            BraceMode::LineGranular => Cow::Borrowed(line.raw),
            BraceMode::LiteralAware => line.blanked(),
        };
        if policy.admits(CfgGate::classify(line.code())) {
            tracker.arm(());
        }
        if let Placement::Inside {
            first_line,
            closes: true,
            ..
        } = tracker.feed(i, &counted)
        {
            regions.push(first_line..i + 1);
        }
    }
    if let Some(first_line) = tracker.open_block() {
        regions.push(first_line..view.lines().len());
    }
    regions
}

/// The body of `line` when the WHOLE line is a G-allow marker comment, or
/// `None`.
///
/// After leading whitespace the line opens with `//` or `///` (never `//!`,
/// never `////`), then optional whitespace, then the `G-allow:` token. The
/// body is the rest of the line trimmed at both ends, and must be non-blank;
/// `// G-allow: -` keeps `-` as its body. A marker trailing code or an
/// attribute, a `/* */` marker and a prose mention inside a doc line are not
/// markers: a marker is a whole comment, never a substring of one.
/// `scripts/audit-orphan-producers.sh` applies the same line grammar, and
/// `tests/infra/fixtures/g_allow_grammar.txt` holds both readers to it.
pub fn g_allow_body(line: &str) -> Option<&str> {
    let comment = line.trim_start().strip_prefix("//")?;
    let comment = match comment.strip_prefix('/') {
        Some(doc) if doc.starts_with('/') => return None,
        Some(doc) => doc,
        None if comment.starts_with('!') => return None,
        None => comment,
    };
    let body = comment.trim_start().strip_prefix("G-allow:")?.trim();
    (!body.is_empty()).then_some(body)
}

/// The block of attribute and comment lines directly above a declaration:
/// the longest tail of `above` (the lines before the declaration, in order)
/// whose every line opens, after leading whitespace, with `#[` or `//`
/// (`///` and `//!` included).
///
/// A blank line, a code line, an inner attribute `#![` (which cannot precede
/// an item) or the continuation of a multi-line attribute ends the block, so
/// nothing beyond one of them can govern the declaration.
pub fn leading_block<S: AsRef<str>>(above: &[S]) -> &[S] {
    let start = above
        .iter()
        .rposition(|line| {
            let head = line.as_ref().trim_start();
            !(head.starts_with("#[") || head.starts_with("//"))
        })
        .map_or(0, |end| end + 1);
    &above[start..]
}

/// The body of the G-allow marker governing the declaration below `above`:
/// the [`g_allow_body`] nearest the declaration within its
/// [`leading_block`], so a marker may sit above the declaration's doc
/// comment and attributes.
pub fn g_allow_marker_for<S: AsRef<str>>(above: &[S]) -> Option<&str> {
    leading_block(above)
        .iter()
        .rev()
        .find_map(|line| g_allow_body(line.as_ref()))
}

/// The text after the attribute's closing `]`, verbatim, when the line
/// (after leading whitespace) opens with an outer attribute that allows
/// `dead_code`: `#[allow(L)]`, or `#[cfg_attr(<pred>, allow(L))]`, where the
/// lint list `L` holds `dead_code` as a whole token. `None` otherwise.
///
/// The `cfg_attr` form counts because in the build its predicate selects,
/// the author opted the item out of dead-code warnings just the same. A doc
/// line that merely mentions the attribute (`/// … #[allow(dead_code)] …`)
/// never opens with it, so it never counts; nor does `dead_codex`, nor a
/// `dead_code` written only in a trailing comment.
pub fn allow_dead_code_attr(line: &str) -> Option<&str> {
    let attr = attribute_call(line.trim_start()).filter(|attr| !attr.inner)?;
    let allows_dead_code = match attr.name {
        "allow" => lists_dead_code(attr.args),
        "cfg_attr" => top_level_items(attr.args).into_iter().skip(1).any(|item| {
            item.trim()
                .strip_prefix("allow")
                .and_then(|rest| rest.trim_start().strip_prefix('('))
                .and_then(|rest| rest.strip_suffix(')'))
                .is_some_and(lists_dead_code)
        }),
        _ => false,
    };
    allows_dead_code.then_some(attr.tail)
}

/// `true` when the lint list `lints` names `dead_code` as a whole token.
fn lists_dead_code(lints: &str) -> bool {
    lints
        .split(|c: char| c == ',' || c.is_whitespace())
        .any(|lint| lint == "dead_code")
}

/// The keywords that introduce a named item, each followed by its name.
const ITEM_KEYWORDS: &[&str] = &[
    "fn",
    "struct",
    "enum",
    "union",
    "trait",
    "type",
    "const",
    "static",
    "mod",
    "macro_rules",
];

/// `true` when the Rust `content` declares `path_item`: a bare item name, or
/// `Type.method` for an item declared inside an `impl` block whose self type
/// is `Type` (`impl Type`, `impl<T> Type<T>`, `impl Trait for Type`, and the
/// same through `&`, `&mut` or `dyn`).
///
/// It reads the code with comments removed and literals blanked, so a name
/// that appears only in a comment or a string declares nothing. A bare name
/// matches an item outside every `impl` block; `Type.method` matches only
/// inside one of `Type`'s. Names compare as whole identifiers. Each `impl`
/// block is tracked by the brace rule [`test_line_mask`] uses, armed by its
/// header rather than an attribute. One whose self type
/// has no name to read (a tuple, a slice, a generic list the header line does
/// not close) is still a block: its items are never `Type.method` for any
/// `Type`, and never bare items either.
// G-allow: consumed by PREGISTRY's registry item resolver, owned by task #8821, which resolves each registry entry's declaring file through it
pub fn declares_item(content: &str, path_item: &str) -> bool {
    let (owner, name) = match path_item.split_once('.') {
        Some((owner, name)) => (Some(owner), name),
        None => (None, path_item),
    };
    let view = CodeView::new(content, CommentSyntax::Slash);
    // Each impl block is tagged with whether it is one of `owner`'s.
    let mut tracker = BlockTracker::new();
    for (i, line) in view.lines().iter().enumerate() {
        let code = line.blanked();
        if let Some(self_type) = impl_header(&code) {
            tracker.arm(owner.is_some_and(|owner| self_type == ImplSelf::Named(owner)));
        }
        let in_scope = match (owner, tracker.feed(i, &code)) {
            (None, Placement::Outside) => true,
            (Some(_), Placement::Inside { tag: is_owner, .. }) => is_owner,
            _ => false,
        };
        if in_scope && declared_names(&code).contains(&name) {
            return true;
        }
    }
    false
}

/// The self type of an `impl` header.
#[derive(Debug, PartialEq, Eq)]
enum ImplSelf<'a> {
    /// The type's name: its last path segment, without generic arguments.
    Named(&'a str),
    /// A type with no name to read on the header line.
    Unnamed,
}

/// The self type of the `impl` header `code` opens, or `None` when `code`
/// opens no `impl` header. The self type is the type after `for`, or else the
/// one after the impl's generics, read past any `&`, lifetime, `mut` and
/// `dyn`.
fn impl_header(code: &str) -> Option<ImplSelf<'_>> {
    let head = code.trim_start();
    let head = head.strip_prefix("unsafe").map_or(head, str::trim_start);
    let rest = head.strip_prefix("impl")?;
    if !rest.starts_with(|c: char| c.is_whitespace() || c == '<') {
        return None;
    }
    let header = skip_generics(rest.trim_start());
    let header = header.split('{').next().unwrap_or(header);
    let header = &header[..word_at(header, "where").unwrap_or(header.len())];
    let self_type = word_at(header, "for").map_or(header, |at| &header[at + "for".len()..]);
    Some(type_name(self_type).map_or(ImplSelf::Unnamed, ImplSelf::Named))
}

/// Byte offset of the first whole-word `word` in `text`: bounded by
/// whitespace or the text's ends, so `for<'a>` is not the word `for`.
fn word_at(text: &str, word: &str) -> Option<usize> {
    text.match_indices(word).map(|(at, _)| at).find(|&at| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        before.is_none_or(char::is_whitespace) && after.is_none_or(char::is_whitespace)
    })
}

/// The name of the type `ty` spells, read past any `&`, lifetime, `mut` and
/// `dyn`: its last path segment, without generic arguments. `None` for a type
/// that has none (a tuple, a slice, a raw pointer, empty text).
fn type_name(ty: &str) -> Option<&str> {
    let mut ty = ty.trim_start();
    loop {
        let rest = if let Some(rest) = ty.strip_prefix('&') {
            rest
        } else if let Some(rest) = ty.strip_prefix('\'') {
            rest.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_')
        } else if let Some(rest) = ["mut", "dyn"].iter().find_map(|kw| {
            ty.strip_prefix(kw)
                .filter(|rest| rest.starts_with(char::is_whitespace))
        }) {
            rest
        } else {
            break;
        };
        ty = rest.trim_start();
    }
    let path = ty.split('<').next().unwrap_or(ty);
    let segment = path.rsplit("::").next().unwrap_or(path);
    let end = segment
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(segment.len());
    Some(&segment[..end]).filter(|name| !name.is_empty())
}

/// `text` past a leading `<…>` generic parameter list, if it opens with one;
/// a `->` inside the list (an `Fn() -> T` bound) is not a closing `>`.
fn skip_generics(text: &str) -> &str {
    if !text.starts_with('<') {
        return text;
    }
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'-' if bytes.get(i + 1) == Some(&b'>') => i += 1,
            b'<' => depth += 1,
            b'>' => {
                depth -= 1;
                if depth == 0 {
                    return &text[i + 1..];
                }
            }
            _ => {}
        }
        i += 1;
    }
    ""
}

/// The names `code` declares: each identifier directly after an
/// [`ITEM_KEYWORDS`] keyword (past the `!` of `macro_rules!` and the `mut` of
/// `static mut`).
fn declared_names(code: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = code;
    while let Some(start) = rest.find(is_ident_start) {
        let word_len = rest[start..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len() - start);
        let word = &rest[start..start + word_len];
        let preceded_by_ident = rest[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        rest = &rest[start + word_len..];
        if preceded_by_ident || !ITEM_KEYWORDS.contains(&word) {
            continue;
        }
        let mut after = rest.trim_start();
        if word == "macro_rules" {
            after = after.strip_prefix('!').map_or("", str::trim_start);
        }
        if word == "static" {
            after = after.strip_prefix("mut ").map_or(after, str::trim_start);
        }
        let name_len = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        if after.starts_with(is_ident_start) {
            names.push(&after[..name_len]);
        }
    }
    names
}

/// `true` for a character that can open a Rust identifier.
fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

/// `true` when the repo-root-relative `path` is a test file: the crate's ONE
/// test-path rule, so every detector draws the production/test line in the
/// same place.
///
/// A caller living only in a test file never counts as production use (P1's
/// caller lookup, P5, PDEAD, PUNTESTED), a stub marker in one is test
/// scaffolding (P2), it holds no old-core work (POLDCORE), and PDIAG never
/// sweeps one. The rule is the union of two older ones, each disjunct kept
/// literally:
/// - a `tests/` prefix or `/tests/` segment, a `_test.rs` suffix, a
///   `__tests__/` directory, or a JS/TS `.test.` / `.spec.` infix;
/// - a `.rs` file stem `tests` or ending `_tests`: the god-file test
///   evictions (`engine_build/tests.rs`, `check_fails_tests.rs`), whose
///   `#[cfg(test)]` sits on the `mod` declaration in the PARENT file, so
///   nothing inside the file itself marks it as test code.
pub fn is_test_path(path: &str) -> bool {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.strip_suffix(".rs").unwrap_or(file);
    path.starts_with("tests/")
        || path.contains("/tests/")
        || path.ends_with("_test.rs")
        || path.contains("__tests__/")
        || path.contains(".test.")
        || path.contains(".spec.")
        || stem == "tests"
        || stem.ends_with("_tests")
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
        (
            "#[cfg(any(test, feature = \"test-support\"))]",
            CfgGate::AnyWithTest,
        ),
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
        for path in [
            "crates/x/src/a.rs",
            "lib/a.ri",
            "gui/src/a.ts",
            "gui/src/A.tsx",
        ] {
            assert_eq!(
                CommentSyntax::for_path(path),
                Some(CommentSyntax::Slash),
                "{path}"
            );
        }
        for path in [
            "scripts/a.sh",
            "scripts/a.py",
            "Cargo.toml",
            "a/b.yaml",
            "c.yml",
        ] {
            assert_eq!(
                CommentSyntax::for_path(path),
                Some(CommentSyntax::Hash),
                "{path}"
            );
        }
        assert_eq!(CommentSyntax::for_path("docs/a.md"), None);
        assert_eq!(CommentSyntax::for_path("Makefile"), None);
    }

    // -- CodeView -----------------------------------------------------------

    /// `(code, comment)` per line of `content` under `syntax`, after checking
    /// the view has exactly one entry per line.
    fn views(content: &str, syntax: CommentSyntax) -> Vec<(String, String)> {
        let view = CodeView::new(content, syntax);
        assert_eq!(
            view.lines().len(),
            content.lines().count(),
            "one entry per line"
        );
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
            views(
                "/* opened\nstill inside the comment\nx */ y",
                CommentSyntax::Slash
            ),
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
            views(
                "let q = '\"'; /* \"phantom\" */ \"b\",",
                CommentSyntax::Slash
            ),
            vec![pair("let q = '\"';   \"b\",", "/* \"phantom\" */")]
        );
        assert_eq!(
            views(
                "    '\"' => \"x\", // renamed from \"y\"",
                CommentSyntax::Slash
            ),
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
        assert_eq!(
            view.lines()[0].code(),
            line,
            "the code view keeps literal contents"
        );
        let lifetime = "fn f<'a>(x: &'a str) { y }";
        let view = CodeView::new(lifetime, CommentSyntax::Slash);
        assert_eq!(
            view.lines()[0].blanked(),
            lifetime,
            "a lifetime is no literal"
        );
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
            assert_eq!(
                views(line, CommentSyntax::Hash),
                vec![pair(line, "")],
                "{line:?}"
            );
        }
    }

    /// KNOWN LIMITATION, pinned so a consumer of `.py` / `.toml` views
    /// starts from the measured grammar: Python and TOML read `#c` in
    /// `x=1#c` as a comment, and Python reads `'it\'s # x'` as one string;
    /// the shell leader reads the first as all code and splits the second.
    #[test]
    fn hash_leader_keeps_the_shell_rule_under_python_and_toml() {
        for path in ["scripts/a.py", "Cargo.toml"] {
            let syntax = CommentSyntax::for_path(path).expect("a mapped extension");
            assert_eq!(views("x=1#c", syntax), vec![pair("x=1#c", "")], "{path}");
        }
        let python = CommentSyntax::for_path("scripts/a.py").expect("a mapped extension");
        assert_eq!(
            views("s = 'it\\'s # x'", python),
            vec![pair("s = 'it\\'s ", "# x'")]
        );
    }

    #[test]
    fn hash_blanked_view_blanks_quoted_strings() {
        let line = "echo \"{\" '}' {";
        let view = CodeView::new(line, CommentSyntax::Hash);
        assert_eq!(view.lines()[0].blanked(), "echo         {");
    }

    // -- test_regions -------------------------------------------------------

    /// `test_regions` over `lines` in BOTH brace modes, asserting they agree
    /// and that [`test_line_mask`] marks exactly the lines of the ranges.
    fn regions(lines: &[&str], policy: TestRegionPolicy) -> Vec<Range<usize>> {
        let content = lines.join("\n");
        let view = CodeView::new(&content, CommentSyntax::Slash);
        let granular = test_regions(&view, policy, BraceMode::LineGranular);
        let aware = test_regions(&view, policy, BraceMode::LiteralAware);
        assert_eq!(granular, aware, "the brace modes disagree on {lines:?}");
        let mask = test_line_mask(&view, policy, BraceMode::LineGranular);
        let marked: Vec<usize> = (0..lines.len()).filter(|&i| mask[i]).collect();
        let spanned: Vec<usize> = granular.iter().cloned().flatten().collect();
        assert_eq!(
            marked, spanned,
            "the mask disagrees with the ranges on {lines:?}"
        );
        granular
    }

    #[test]
    fn a_region_spans_the_block_from_its_open_line_to_its_close_line() {
        let src = [
            "#[cfg(test)]",
            "mod tests {",
            "    fn t() {}",
            "}",
            "fn prod() {}",
        ];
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
        let src = [
            "#[cfg(test)]",
            "// note { ; }",
            "/* c; { */",
            "mod t {",
            "}",
        ];
        assert_eq!(regions(&src, TEST_ONLY_STRICT), vec![3..5]);
    }

    #[test]
    fn a_multi_line_signature_stays_pending_until_its_brace() {
        let src = [
            "#[cfg(test)]",
            "fn helper(",
            "    a: u32,",
            ") -> u32 {",
            "    a",
            "}",
        ];
        assert_eq!(regions(&src, TEST_ONLY_STRICT), vec![3..6]);
    }

    #[test]
    fn an_allman_brace_opens_the_region() {
        let src = [
            "#[cfg(test)]",
            "mod m",
            "{",
            "    fn t() {}",
            "}",
            "fn prod() {}",
        ];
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
        assert_eq!(
            regions(&stray, TEST_ONLY_STRICT),
            vec![3..5],
            "depth floors at zero"
        );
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
        let view = CodeView::new(&content, CommentSyntax::Slash);
        assert_eq!(
            test_regions(&view, TEST_ONLY_STRICT, BraceMode::LiteralAware),
            vec![1..5]
        );
        assert_eq!(
            test_regions(&view, TEST_ONLY_STRICT, BraceMode::LineGranular),
            vec![1..6]
        );
    }
    // -- G-allow grammar ----------------------------------------------------

    /// The corpus both readers of the G-allow grammar are pinned against.
    const G_ALLOW_CORPUS: &str = include_str!("../../../tests/infra/fixtures/g_allow_grammar.txt");

    /// One corpus case: the lines directly above a declaration, and the
    /// marker body expected to govern it.
    struct CorpusCase<'a> {
        name: &'a str,
        expected: Option<&'a str>,
        above: Vec<&'a str>,
    }

    /// Parse the corpus's `@@` format (its header states it), panicking on
    /// anything that does not fit it.
    fn corpus_cases(text: &str) -> Vec<CorpusCase<'_>> {
        let mut cases = Vec::new();
        let mut open: Option<CorpusCase<'_>> = None;
        for (n, line) in text.lines().enumerate() {
            let at = n + 1;
            match (line.strip_prefix("@@"), open.as_mut()) {
                (Some(" decl"), Some(_)) => cases.extend(open.take()),
                (Some(" trailing-whitespace"), Some(case)) => assert!(
                    case.above
                        .last()
                        .is_some_and(|above| above.ends_with(char::is_whitespace)),
                    "corpus line {at}: the case line above has lost its trailing whitespace"
                ),
                (Some(directive), Some(_)) => {
                    panic!("corpus line {at}: {directive:?} inside a case")
                }
                (None, Some(case)) => case.above.push(line),
                (Some(directive), None) => {
                    if let Some(header) = directive.strip_prefix(" case ") {
                        let (name, expected) = header
                            .split_once(" => ")
                            .unwrap_or_else(|| panic!("corpus line {at}: no ` => ` in {header:?}"));
                        assert!(
                            name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
                            "corpus line {at}: {name:?} is not a Rust identifier"
                        );
                        open = Some(CorpusCase {
                            name,
                            expected: (expected != "NONE").then_some(expected),
                            above: Vec::new(),
                        });
                    } else {
                        assert!(
                            directive == " --" || directive.starts_with(" -- "),
                            "corpus line {at}: unknown directive {directive:?}"
                        );
                    }
                }
                (None, None) => assert!(
                    line.trim().is_empty(),
                    "corpus line {at}: text outside a case: {line:?}"
                ),
            }
        }
        assert!(open.is_none(), "the corpus ends inside a case");
        cases
    }

    #[test]
    #[should_panic(expected = "lost its trailing whitespace")]
    fn corpus_cases_refuses_a_stripped_trailing_whitespace_line() {
        corpus_cases("@@ case c => NONE\n// G-allow:\n@@ trailing-whitespace\n@@ decl\n");
    }

    /// B10, the Rust half: every corpus case resolves to its expected body.
    /// `tests/infra/test_audit_orphan_producers_g_allow.py` holds the script
    /// to the same corpus.
    #[test]
    fn g_allow_marker_for_resolves_every_corpus_case() {
        let cases = corpus_cases(G_ALLOW_CORPUS);
        assert!(!cases.is_empty(), "the corpus parsed to zero cases");
        for case in &cases {
            assert_eq!(
                g_allow_marker_for(&case.above),
                case.expected,
                "corpus case {}",
                case.name
            );
        }
    }

    #[test]
    fn g_allow_body_reads_a_whole_line_marker() {
        for (line, body) in [
            ("// G-allow: foo #1", "foo #1"),
            ("    // G-allow: bar", "bar"),
            ("/// G-allow: doc form", "doc form"),
            ("//G-allow:x", "x"),
            ("// G-allow: padded   ", "padded"),
            ("// G-allow: -", "-"),
            (
                "// G-allow: consumer pending task #4743 (volume-mesh §8)",
                "consumer pending task #4743 (volume-mesh §8)",
            ),
        ] {
            assert_eq!(g_allow_body(line), Some(body), "{line:?}");
        }
    }

    #[test]
    fn g_allow_body_rejects_everything_but_a_whole_line_marker() {
        for line in [
            "// G-allow:",
            "// G-allow:   ",
            "//! G-allow: inner doc",
            "//// G-allow: four slashes",
            "/* G-allow: block */",
            "#[allow(dead_code)] // G-allow: trailing",
            "let x = 1; // G-allow: trailing",
            "/// Carries a `// G-allow:` marker when it has no caller.",
            "// note: G-allow: not at the start",
            "// TODO: foo",
            "fn dispatch_volume_mesh()",
        ] {
            assert_eq!(g_allow_body(line), None, "{line:?}");
        }
    }

    /// DIVERGENCE PIN: the G-allow grammar is deliberately NOT
    /// `scan_util::allow_marker_body`, the free-floating reader the escape
    /// markers share.
    ///
    /// The trailing line below is the shape
    /// `crates/reify-stdlib/src/dynamics/mass_props.rs` carried before this
    /// task moved its marker onto its own line. The G-allow grammar reads no
    /// marker in it, while the free-floating grammar finds one; converging
    /// the two would admit every trailing mention into PTODO's hard-gated
    /// G-allow owner-cite lane. The free-floating grammar also strips one
    /// leading separator, so a body that is only `-` collapses to blank there
    /// but stays a body here.
    #[test]
    fn g_allow_grammar_deliberately_diverges_from_shared_marker_body() {
        let trailing = "#[allow(dead_code)] // G-allow: test-only analytic \
                        ground-truth closed form; KGQ wiring into \
                        body_mass_props landed via #3829 (done) + #4237 \
                        dynamics_ops seam (done); fn is permanent test-only \
                        helper, zero production callers by design";
        assert_eq!(g_allow_body(trailing), None);
        let shared = crate::scan_util::allow_marker_body(trailing, "G-allow:");
        assert!(
            shared.is_some_and(|b| b.starts_with("test-only analytic")),
            "the free-floating grammar finds a body in a trailing marker; got {shared:?}"
        );
        assert_eq!(g_allow_body("// G-allow: -"), Some("-"));
        assert_eq!(
            crate::scan_util::allow_marker_body("// G-allow: -", "G-allow:"),
            None
        );
    }
    // -- allow_dead_code_attr -----------------------------------------------

    /// Positive pins, the attribute's tail returned verbatim. The first is
    /// shaped after `crates/reify-eval/src/engine_build.rs`'s real line.
    #[test]
    fn allow_dead_code_attr_returns_the_tail_after_the_attribute() {
        for (line, tail) in [
            (
                "#[allow(dead_code)] // production wiring pending task #4744 (volume-mesh)",
                " // production wiring pending task #4744 (volume-mesh)",
            ),
            (
                "    #[allow(dead_code)] // consumed by #4744 step-20",
                " // consumed by #4744 step-20",
            ),
            (
                "#[allow(dead_code, unused_variables)] // pending #1234",
                " // pending #1234",
            ),
            (
                "#[allow( unused_variables , dead_code )]   // pending #1234",
                "   // pending #1234",
            ),
            ("#[allow(dead_code)]", ""),
            ("#[allow(dead_code)]   ", "   "),
            ("#[allow(dead_code)] pub fn f() {}", " pub fn f() {}"),
            ("#[cfg_attr(not(test), allow(dead_code))]", ""),
            (
                "#[cfg_attr(feature = \"x\", allow(unused, dead_code))] // r",
                " // r",
            ),
        ] {
            assert_eq!(allow_dead_code_attr(line), Some(tail), "{line:?}");
        }
    }

    /// Negative pins. The `///` / `//!` rows are load-bearing: shaped after
    /// `crates/reify-core/src/diagnostics.rs`, a doc comment that merely
    /// MENTIONS the attribute, which must never read as one.
    #[test]
    fn allow_dead_code_attr_rejects_all_but_a_dead_code_allow() {
        for line in [
            "/// This function is `#[allow(dead_code)]` pending the wiring",
            "//! module prose about `#[allow(dead_code)]` pending work",
            "#[allow(unused)]  // pending #1234",
            "#[allow(deprecated)] // dead_code appears only in prose here",
            "#[allow(dead_codex)] // pending #1234",
            "#[allow(dead_codex)]",
            "#[cfg_attr(feature = \"dead_code\", allow(unused))]",
            "#![allow(dead_code)]",
            "let x = 1; // pending #1234",
        ] {
            assert_eq!(allow_dead_code_attr(line), None, "{line:?}");
        }
    }

    // -- declares_item ------------------------------------------------------

    /// A file declaring one of each item shape, used by both item tests.
    const ITEMS: &str = r#"
fn free() {}
pub(crate) async fn fetch(x: u32) -> u32 {
    x
}
pub struct Widget;
enum Shape {
    Round,
}
pub trait Kernel {}
type Alias = u32;
const LIMIT: usize = 3;
static mut COUNTER: u32 = 0;
mod inner {}
macro_rules! make_thing {
    () => {};
}
impl Widget {
    pub fn build(&self) {}
}
impl<T> Holder<T> {
    fn take(self) -> T {
        self.0
    }
}
impl Kernel for Widget {
    fn eval(&self) {}
}
fn helper() {}
// fn ghost() {}
/* struct Phantom; */
const S: &str = "fn spectre() {}";
struct FooBar;
impl std::fmt::Display for &Widget {
    fn fmt(&self) {}
}
impl<'a> Kernel for &'a mut Holder<u8> {
    fn borrowed(&self) {}
}
impl dyn Kernel {
    fn erased(&self) {}
}
impl Kernel for (Widget, Widget) {
    fn pair(&self) {}
}
impl<
    T,
> Holder<T> {
    fn split(self) {}
}
"#;

    #[test]
    fn declares_item_finds_every_item_shape() {
        for item in [
            "free",
            "fetch",
            "Widget",
            "Shape",
            "Kernel",
            "Alias",
            "LIMIT",
            "COUNTER",
            "inner",
            "make_thing",
            "Widget.build",
            "Holder.take",
            "Widget.eval",
            "Widget.fmt",
            "Holder.borrowed",
            "Kernel.erased",
        ] {
            assert!(declares_item(ITEMS, item), "{item} is declared");
        }
    }

    /// The last rows are the methods of impl blocks behind `&`, `dyn`, a
    /// tuple or a generic list the header line does not close: each is inside
    /// an impl block, so none is a bare item, and a nameless self type owns
    /// no `Type.method`.
    #[test]
    fn declares_item_rejects_what_is_not_that_item() {
        for item in [
            "Holder.build",
            "Widget.take",
            "ghost",
            "Phantom",
            "spectre",
            "Foo",
            "Widget.helper",
            "Widget.free",
            "fmt",
            "borrowed",
            "erased",
            "dyn.erased",
            "pair",
            "Widget.pair",
            "split",
        ] {
            assert!(!declares_item(ITEMS, item), "{item} is not declared");
        }
    }

    #[test]
    fn impl_header_reads_the_self_type_past_references_and_dyn() {
        for (code, self_type) in [
            ("impl Widget {", ImplSelf::Named("Widget")),
            (
                "unsafe impl<T: Send> Send for Holder<T> {}",
                ImplSelf::Named("Holder"),
            ),
            ("impl Display for &Bar {", ImplSelf::Named("Bar")),
            (
                "impl<'a> Trait for &'a mut crate::m::Bar<'a> {",
                ImplSelf::Named("Bar"),
            ),
            ("impl dyn Kernel {", ImplSelf::Named("Kernel")),
            (
                "impl<F> T for F where F: for<'a> Fn(&'a u8) {",
                ImplSelf::Named("F"),
            ),
            ("impl Trait for (A, B) {", ImplSelf::Unnamed),
            ("impl Trait for [u8] {", ImplSelf::Unnamed),
            ("impl<", ImplSelf::Unnamed),
        ] {
            assert_eq!(impl_header(code), Some(self_type), "{code:?}");
        }
        for code in [
            "fn f() -> impl Iterator {",
            "impl_trait_for!(X);",
            "let x = 1;",
        ] {
            assert_eq!(impl_header(code), None, "{code:?}");
        }
    }
    // -- is_test_path -------------------------------------------------------

    /// Rows from both of the rules the union replaces: lib.rs's path rule and
    /// PDIAG's sweep gate 4 (a `tests` stem or a `*_tests` stem).
    #[test]
    fn is_test_path_is_the_union_of_both_rules() {
        for path in [
            "tests/foo.rs",
            "crates/x/tests/a.rs",
            "crates/x/src/a_test.rs",
            "gui/src/__tests__/a.ts",
            "gui/src/a.test.ts",
            "gui/src/a.spec.tsx",
            "crates/reify-eval/src/engine_build/tests.rs",
            "crates/reify-cli/src/check_verdict/check_fails_tests.rs",
        ] {
            assert!(is_test_path(path), "{path} is a test path");
        }
        for path in [
            "crates/x/src/testing.rs",
            "crates/x/src/latest.rs",
            "crates/x/src/tests_support.rs",
            "crates/x/build.rs",
        ] {
            assert!(!is_test_path(path), "{path} is not a test path");
        }
    }
}
