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
pub fn lexical_context_at(source: &str, offset: usize) -> LexicalContext {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_reify::language().into())
        .expect("Error loading Reify grammar");
    let Some(tree) = parser.parse(source, None) else {
        return LexicalContext::Code;
    };
    let leaves = leaves_of(tree.root_node());

    if let Some(trivia) = leaves
        .iter()
        .find(|leaf| holds(**leaf, offset))
        .and_then(|leaf| trivia_of(*leaf))
    {
        return trivia;
    }

    let anchor = leaves
        .iter()
        .find(|leaf| {
            leaf.kind() == "identifier" && leaf.start_byte() <= offset && offset <= leaf.end_byte()
        })
        .map_or(offset, |identifier| identifier.start_byte());
    let Some(preceding) = leaves
        .iter()
        .rev()
        .find(|leaf| is_significant(**leaf) && leaf.end_byte() <= anchor)
    else {
        return LexicalContext::Code;
    };

    if is_token(*preceding, ".") {
        LexicalContext::AfterMemberDot {
            dot: SourceSpan::new(preceding.start_byte() as u32, preceding.end_byte() as u32),
        }
    } else if is_token(*preceding, ":") && is_decl_type_colon(*preceding) {
        LexicalContext::AfterDeclTypeColon
    } else {
        LexicalContext::Code
    }
}

/// Every leaf of the tree in source order, comments and MISSING leaves included.
fn leaves_of(root: Node<'_>) -> Vec<Node<'_>> {
    let mut leaves = Vec::new();
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if node.child_count() == 0 {
            leaves.push(node);
        } else if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return leaves;
            }
        }
    }
}

/// Whether `offset` falls inside `leaf`'s text. A line comment also holds its
/// end byte: the newline (or end of file) it stops before is where its text
/// is still being typed.
fn holds(leaf: Node<'_>, offset: usize) -> bool {
    let end = leaf.end_byte();
    leaf.start_byte() <= offset
        && (offset < end || (offset == end && leaf.kind() == "line_comment"))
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
    let before: Vec<Node<'_>> = leaves_of(parent)
        .into_iter()
        .filter(|leaf| is_significant(*leaf) && leaf.end_byte() <= colon.start_byte())
        .collect();
    match before.as_slice() {
        // `let x: ` — one ERROR holding the keyword, the name and the colon.
        [.., keyword, name] => {
            BINDING_KEYWORDS.iter().any(|word| is_token(*keyword, word))
                && name.kind() == "identifier"
        }
        // `param x: ` — the declaration survives and the colon alone is
        // dropped into the ERROR that follows it.
        [] => preceding_declaration(parent).is_some_and(|decl| {
            BINDING_DECLARATIONS.contains(&decl.kind())
                && decl.child_by_field_name("type").is_none()
                && decl.child_by_field_name("structure_name").is_none()
        }),
        [_] => false,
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
