//! The cross-feature agreement fixture: one row table, and one test per
//! feature asserting that the feature acts on exactly the target
//! [`resolve_cursor`] classifies the row's cursor as.

use reify_ast::ParsedModule;
use reify_core::ModulePath;

use super::bindings::BindingKind;
use super::{CursorTarget, Trivia, ValueBinding, resolve_cursor};
use crate::convert::{offset_to_position, position_to_offset};
use crate::test_fixtures::test_uri;

/// The target class a row's cursor resolves to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    MemberSegment,
    LambdaParam,
    Inherited,
    Comment,
    String,
    None,
}

/// A span of a row's source: `len` bytes from `delta` past the first
/// occurrence of `marker`.
struct Site {
    marker: &'static str,
    delta: usize,
    len: usize,
}

struct Row {
    label: &'static str,
    source: &'static str,
    /// The cursor: the first byte of this site.
    cursor: Site,
    class: Class,
    /// Where go-to-definition lands, if anywhere.
    goto: Option<Site>,
    /// The reference set (declaration included), ascending, if any.
    refs: Option<&'static [Site]>,
}

const MEMBER_SOURCE: &str = "\
structure Bolt {
    /// The shank diameter.
    param diameter : Length = 8mm
}
structure Holder {
    param diameter : Length = 3mm
    sub h = Bolt()
    let d = h.diameter
}";

/// Deliberately incomplete: the caret sits after the trailing space.
const INCOMPLETE_SOURCE: &str = "structure Bolt {\n    param length : Length = 1mm\n}\nstructure Asm {\n    sub bolt = Bolt(length: \n}";

const LAMBDA_SOURCE: &str = "\
fn area(x: Length) -> Length { x }
structure S {
    let g = |area| area
}";

const INHERITED_SOURCE: &str = "\
fn x(a: Real) -> Real { a }
trait T {
    param x : Real = 0.5
}
structure def S : T {
    let y = x
}";

const COMMENT_SOURCE: &str = "\
structure Bolt {
    param d : Length = 1mm // mentions Bolt here
}";

const STRING_SOURCE: &str = "\
structure Bolt {
    param label : String = \"Bolt\"
}";

const ROWS: &[Row] = &[
    Row {
        label: "member segment `h.diameter`",
        source: MEMBER_SOURCE,
        cursor: Site {
            marker: "h.diameter",
            delta: 2,
            len: 8,
        },
        class: Class::MemberSegment,
        goto: Some(Site {
            marker: "param diameter : Length = 8mm",
            delta: 0,
            len: "param diameter : Length = 8mm".len(),
        }),
        refs: None,
    },
    Row {
        label: "incomplete named argument `Bolt(length: `",
        source: INCOMPLETE_SOURCE,
        cursor: Site {
            marker: "Bolt(length: ",
            delta: "Bolt(length: ".len(),
            len: 0,
        },
        class: Class::None,
        goto: None,
        refs: None,
    },
    Row {
        label: "lambda param shadowing a top-level fn",
        source: LAMBDA_SOURCE,
        cursor: Site {
            marker: "| area",
            delta: 2,
            len: 4,
        },
        class: Class::LambdaParam,
        goto: Some(Site {
            marker: "|area|",
            delta: 1,
            len: 4,
        }),
        refs: Some(&[
            Site {
                marker: "|area|",
                delta: 1,
                len: 4,
            },
            Site {
                marker: "| area",
                delta: 2,
                len: 4,
            },
        ]),
    },
    Row {
        label: "member inherited from a conformed trait, beside a same-named fn",
        source: INHERITED_SOURCE,
        cursor: Site {
            marker: "let y = x",
            delta: 8,
            len: 1,
        },
        class: Class::Inherited,
        goto: Some(Site {
            marker: "param x : Real = 0.5",
            delta: 0,
            len: "param x : Real = 0.5".len(),
        }),
        refs: Some(&[
            Site {
                marker: "param x : Real = 0.5",
                delta: 6,
                len: 1,
            },
            Site {
                marker: "let y = x",
                delta: 8,
                len: 1,
            },
        ]),
    },
    Row {
        label: "declaration name inside a comment",
        source: COMMENT_SOURCE,
        cursor: Site {
            marker: "mentions Bolt",
            delta: "mentions ".len(),
            len: 4,
        },
        class: Class::Comment,
        goto: None,
        refs: None,
    },
    Row {
        label: "declaration name inside a string literal",
        source: STRING_SOURCE,
        cursor: Site {
            marker: "\"Bolt\"",
            delta: 1,
            len: 4,
        },
        class: Class::String,
        goto: None,
        refs: None,
    },
];

impl Site {
    fn start(&self, source: &str) -> usize {
        let at = source
            .find(self.marker)
            .unwrap_or_else(|| panic!("marker {:?} not found in {source:?}", self.marker));
        at + self.delta
    }

    fn range(&self, source: &str) -> (usize, usize) {
        let start = self.start(source);
        (start, start + self.len)
    }
}

impl Row {
    fn parse(&self) -> ParsedModule {
        reify_compiler::parse_with_stdlib(self.source, ModulePath::single("test"))
    }

    fn offset(&self) -> usize {
        self.cursor.start(self.source)
    }
}

fn class_of(target: &CursorTarget<'_>) -> Class {
    match target {
        CursorTarget::MemberSegment { .. } => Class::MemberSegment,
        CursorTarget::ValueUse {
            binding: ValueBinding::Local(binding),
            ..
        } if binding.kind == BindingKind::LambdaParam => Class::LambdaParam,
        CursorTarget::ValueUse {
            binding: ValueBinding::Inherited(_),
            ..
        } => Class::Inherited,
        CursorTarget::Trivia(Trivia::Comment) => Class::Comment,
        CursorTarget::Trivia(Trivia::String) => Class::String,
        CursorTarget::None => Class::None,
        other => panic!("no agreement-fixture class for {other:?}"),
    }
}

#[test]
fn rows_resolve_to_their_class() {
    for row in ROWS {
        let parsed = row.parse();
        let target = resolve_cursor(&parsed, row.source, row.offset());
        assert_eq!(class_of(&target), row.class, "{}", row.label);
    }
}

#[test]
fn goto_def_agrees_with_the_cursor_target() {
    for row in ROWS {
        let parsed = row.parse();
        let position = offset_to_position(row.source, row.offset() as u32);
        let landed = crate::goto_def::compute_goto_definition_with_parsed(
            &parsed,
            row.source,
            &test_uri(),
            position,
        )
        .map(|location| {
            (
                position_to_offset(row.source, location.range.start),
                position_to_offset(row.source, location.range.end),
            )
        });
        let expected = row.goto.as_ref().map(|site| site.range(row.source));
        assert_eq!(landed, expected, "{}", row.label);
    }
}

#[test]
fn hover_agrees_with_the_cursor_target() {
    for row in ROWS {
        let ctx = crate::analysis::AnalysisContext::new(row.source, &test_uri());
        let position = offset_to_position(row.source, row.offset() as u32);
        let markdown =
            crate::hover::compute_hover_in_context(&ctx, row.source, position).map(|hover| {
                match hover.contents {
                    tower_lsp::lsp_types::HoverContents::Markup(markup) => markup.value,
                    other => panic!("{}: hover must be markdown, got {other:?}", row.label),
                }
            });
        match row.class {
            Class::MemberSegment => {
                let markdown = markdown.unwrap_or_else(|| panic!("{}: no hover", row.label));
                assert!(
                    markdown.starts_with("```reify\nparam diameter: ")
                        && markdown.contains("The shank diameter."),
                    "{}: must render Bolt's member, got {markdown}",
                    row.label
                );
                assert!(
                    !markdown.contains(" = "),
                    "{}: must show neither Holder's own member's value nor a \
                     template default as the instance's value, got {markdown}",
                    row.label
                );
            }
            Class::LambdaParam => {
                let markdown = markdown.unwrap_or_else(|| panic!("{}: no hover", row.label));
                assert!(
                    markdown.contains("area") && markdown.contains("lambda parameter"),
                    "{}: must render the lambda binder, got {markdown}",
                    row.label
                );
                assert!(
                    !markdown.contains("fn area("),
                    "{}: must not render the shadowed top-level fn, got {markdown}",
                    row.label
                );
            }
            Class::Inherited => {
                let markdown = markdown.unwrap_or_else(|| panic!("{}: no hover", row.label));
                assert!(
                    markdown.starts_with("```reify\nparam x: "),
                    "{}: must render the trait's member, got {markdown}",
                    row.label
                );
                assert!(
                    !markdown.contains("fn x("),
                    "{}: must not render the same-named top-level fn, got {markdown}",
                    row.label
                );
            }
            Class::Comment | Class::String | Class::None => {
                assert_eq!(markdown, None, "{}", row.label);
            }
        }
    }
}

/// The byte ranges of `locations` in `source`, ascending.
fn offsets_of(
    source: &str,
    ranges: impl Iterator<Item = tower_lsp::lsp_types::Range>,
) -> Vec<(usize, usize)> {
    let mut offsets: Vec<(usize, usize)> = ranges
        .map(|range| {
            (
                position_to_offset(source, range.start),
                position_to_offset(source, range.end),
            )
        })
        .collect();
    offsets.sort_unstable();
    offsets
}

#[test]
fn references_agree_with_the_cursor_target() {
    for row in ROWS {
        let parsed = row.parse();
        let position = offset_to_position(row.source, row.offset() as u32);
        let expected = row.refs.map(|sites| {
            sites
                .iter()
                .map(|site| site.range(row.source))
                .collect::<Vec<_>>()
        });

        let single = crate::references::collect_references(row.source, &parsed, position, true)
            .map(|set| {
                set.references
                    .iter()
                    .map(|span| (span.start as usize, span.end as usize))
                    .collect::<Vec<_>>()
            });
        assert_eq!(single, expected, "{}: single-file references", row.label);

        let no_import = |_: &str| -> Option<(tower_lsp::lsp_types::Url, String)> { None };
        let cross = crate::references::compute_references_cross_file(
            row.source,
            &parsed,
            &test_uri(),
            position,
            true,
            &[],
            &no_import,
        )
        .map(|locations| offsets_of(row.source, locations.into_iter().map(|l| l.range)));
        assert_eq!(cross, expected, "{}: cross-file references", row.label);

        let highlights =
            crate::references::compute_document_highlights(row.source, &parsed, position)
                .map(|highlights| offsets_of(row.source, highlights.into_iter().map(|h| h.range)));
        assert_eq!(highlights, expected, "{}: document highlights", row.label);
    }
}

#[test]
fn completion_agrees_with_the_cursor_target() {
    use crate::completion::{CursorContext, compute_completions_in_context, determine_context};

    for row in ROWS {
        let ctx = crate::analysis::AnalysisContext::new(row.source, &test_uri());
        // For completion the cursor is the caret, which follows the word
        // being typed.
        let (_, caret) = row.cursor.range(row.source);
        let position = offset_to_position(row.source, caret as u32);
        let context = determine_context(row.source, position, &ctx);
        match row.class {
            Class::MemberSegment => assert!(
                matches!(context, CursorContext::DotAccess),
                "{}: got {context:?}",
                row.label
            ),
            Class::LambdaParam | Class::Inherited | Class::None => assert!(
                matches!(context, CursorContext::Expression { .. }),
                "{}: got {context:?}",
                row.label
            ),
            Class::Comment | Class::String => {
                assert!(
                    matches!(context, CursorContext::Trivia),
                    "{}: got {context:?}",
                    row.label
                );
                let items = compute_completions_in_context(&ctx, row.source, position);
                assert!(
                    items.is_empty(),
                    "{}: no completions inside a comment or string, got {:?}",
                    row.label,
                    items.iter().map(|item| &item.label).collect::<Vec<_>>()
                );
            }
        }
    }
}
