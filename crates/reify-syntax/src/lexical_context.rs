//! What the concrete syntax says about one byte offset — comment, string
//! literal, or the `.` / `:` that error recovery hides from the lowered AST.

use reify_core::SourceSpan;
use tree_sitter::Node;

/// The lexical situation of a byte offset, read from the concrete syntax tree.
///
/// The lowered AST cannot answer these: it drops comments, and on incomplete
/// input (`let x = part.`, `param x: `) error recovery puts the trailing `.` or
/// `:` into an ERROR node the lowering discards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexicalContext {
    /// Inside a line, block or doc comment. A line comment runs to the end
    /// of its line, so a caret at that end is inside it too.
    Comment,
    /// Inside a string literal, or inside the literal text of an interpolated
    /// string (an interpolation hole is code).
    String,
    /// The identifier at the offset, or the caret, follows a member-access `.`.
    AfterMemberDot {
        /// The span of that `.` token.
        dot: SourceSpan,
    },
    /// The identifier at the offset, or the caret, follows the `:` that
    /// separates a `param`, `let` or `sub` declaration's name from its type.
    AfterDeclTypeColon,
    /// Anything else.
    Code,
}

/// Classify `offset` in `source` from one tree-sitter parse.
///
/// A comment or string leaf containing the offset decides first. Otherwise
/// the identifier at the offset (or ending at it) is skipped, and the last
/// significant leaf before it decides: a `.` token, or a declaration's own
/// type `:`, including the shapes error recovery gives an incomplete line.
/// Only the path down to the offset is walked, never the whole tree.
pub fn lexical_context_at(source: &str, offset: usize) -> LexicalContext {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_reify::language().into())
        .expect("Error loading Reify grammar");
    let Some(tree) = parser.parse(source, None) else {
        return LexicalContext::Code;
    };
    let root = tree.root_node();
    let holding = leaf_holding(root, offset);
    let ending_here =
        last_leaf_ending_by(root, offset, &|_| true).filter(|leaf| leaf.end_byte() == offset);

    if let Some(trivia) = holding.and_then(trivia_of).or_else(|| {
        ending_here
            .filter(|leaf| leaf.kind() == "line_comment")
            .map(|_| LexicalContext::Comment)
    }) {
        return trivia;
    }

    let anchor = ending_here
        .into_iter()
        .chain(holding)
        .find(|leaf| leaf.kind() == "identifier")
        .map_or(offset, |identifier| identifier.start_byte());
    let Some(preceding) = last_leaf_ending_by(root, anchor, &is_significant) else {
        return LexicalContext::Code;
    };

    if is_token(preceding, ".") {
        LexicalContext::AfterMemberDot {
            dot: SourceSpan::new(preceding.start_byte() as u32, preceding.end_byte() as u32),
        }
    } else if is_token(preceding, ":") && is_decl_type_colon(preceding) {
        LexicalContext::AfterDeclTypeColon
    } else {
        LexicalContext::Code
    }
}

/// The leaf of `node` whose text holds the byte at `offset`.
fn leaf_holding(node: Node<'_>, offset: usize) -> Option<Node<'_>> {
    if !(node.start_byte() <= offset && offset < node.end_byte()) {
        return None;
    }
    if node.child_count() == 0 {
        return Some(node);
    }
    let mut cursor = node.walk();
    let child = node
        .children(&mut cursor)
        .find(|child| child.start_byte() <= offset && offset < child.end_byte())?;
    leaf_holding(child, offset)
}

/// The last non-empty leaf of `node` that ends at or before byte `end` and
/// passes `accept`, comments included. Only children starting before `end`
/// can hold such a leaf, so the walk descends along the path to `end`.
fn last_leaf_ending_by<'t>(
    node: Node<'t>,
    end: usize,
    accept: &dyn Fn(Node<'t>) -> bool,
) -> Option<Node<'t>> {
    if node.child_count() == 0 {
        let fits = node.start_byte() < node.end_byte() && node.end_byte() <= end;
        return (fits && accept(node)).then_some(node);
    }
    let mut cursor = node.walk();
    let children: Vec<Node<'t>> = node.children(&mut cursor).collect();
    children
        .into_iter()
        .rev()
        .filter(|child| child.start_byte() < end)
        .find_map(|child| last_leaf_ending_by(child, end, accept))
}

/// `Comment` or `String` when `leaf` is comment or string-literal text.
fn trivia_of(leaf: Node<'_>) -> Option<LexicalContext> {
    match leaf.kind() {
        "line_comment" | "block_comment" => return Some(LexicalContext::Comment),
        "string_literal" => return Some(LexicalContext::String),
        _ => {}
    }
    let mut ancestor = leaf.parent();
    while let Some(node) = ancestor {
        match node.kind() {
            "interpolation" => return None,
            "interpolated_string" => return Some(LexicalContext::String),
            _ => ancestor = node.parent(),
        }
    }
    None
}

/// A leaf that is real source text: not a comment, not a zero-width MISSING
/// leaf inserted by error recovery.
fn is_significant(leaf: Node<'_>) -> bool {
    !leaf.is_extra() && !leaf.is_missing() && leaf.start_byte() < leaf.end_byte()
}

fn is_token(leaf: Node<'_>, text: &str) -> bool {
    !leaf.is_named() && leaf.kind() == text
}

const BINDING_DECLARATIONS: [&str; 3] = ["param_declaration", "let_declaration", "sub_declaration"];
const BINDING_KEYWORDS: [&str; 3] = ["param", "let", "sub"];

/// Whether the `:` token `colon` separates a `param` / `let` / `sub`
/// declaration's name from its type, in a complete declaration or in one of
/// the two shapes error recovery gives an incomplete one.
fn is_decl_type_colon(colon: Node<'_>) -> bool {
    let Some(parent) = colon.parent() else {
        return false;
    };
    if BINDING_DECLARATIONS.contains(&parent.kind()) {
        return true;
    }
    if !parent.is_error() {
        return false;
    }
    let name = last_leaf_ending_by(parent, colon.start_byte(), &is_significant);
    let keyword =
        name.and_then(|name| last_leaf_ending_by(parent, name.start_byte(), &is_significant));
    match (keyword, name) {
        // `let x: ` — one ERROR holding the keyword, the name and the colon.
        (Some(keyword), Some(name)) => {
            BINDING_KEYWORDS.iter().any(|word| is_token(keyword, word))
                && name.kind() == "identifier"
        }
        // `param x: ` — the declaration survives and the colon alone is
        // dropped into the ERROR that follows it.
        (None, None) => preceding_declaration(parent).is_some_and(|decl| {
            BINDING_DECLARATIONS.contains(&decl.kind())
                && decl.child_by_field_name("type").is_none()
                && decl.child_by_field_name("structure_name").is_none()
        }),
        (None, Some(_)) | (Some(_), None) => false,
    }
}

/// The named sibling before `node`, skipping comments.
fn preceding_declaration(node: Node<'_>) -> Option<Node<'_>> {
    let mut sibling = node.prev_named_sibling();
    while let Some(candidate) = sibling {
        if !candidate.is_extra() {
            return Some(candidate);
        }
        sibling = candidate.prev_named_sibling();
    }
    None
}
