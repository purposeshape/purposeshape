//! Scrapes a chunk's `rejected --> accepted` row blocks and holds each row to a
//! compile-layer slot's rejection contract.

use reify_test_support::named_slot_argument;

use crate::chunk_markdown::tagged_fence_bodies;
use crate::module_compile::{ModuleCompile, compile_module};

/// Separator between a rejected form and its accepted migration, on one row.
///
/// `-->` and not `=>`: `=>` is Reify match-arm syntax and would be ambiguous
/// inside a form, whereas `-->` cannot occur in either column.
const ROW_SEPARATOR: &str = "-->";

/// `s` with EVERY whitespace character removed, so two spellings of the same
/// call form compare equal.
///
/// Not `split_whitespace().join(" ")`, which only collapses RUNS and so still
/// distinguishes `box(0, 0, 0)` from the equally-valid `box(0,0,0)`. A doc edit
/// to the tighter spelling would then fail with "the chunk no longer documents
/// `box(0, 0, 0)`", sending the reader hunting for a row that is in fact still
/// there — a false negative dressed as a deletion.
pub(crate) fn squash_whitespace(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Wrap one documented FORM in the minimal compilable module the rejected-forms
/// block is written against.
///
/// `g` IS BOUND FOR THE FORM. The chunk writes `translate(g, 0, 0, 5)`
/// because that is the shape an author recognises from their own file; a free
/// `g` would fail to resolve and the rejection assertion below would pass for
/// entirely the wrong reason. Binding it here keeps the documented row readable
/// AND keeps the assertion about the units gate. This contract is restated in
/// the chunk's own SYNC note, so a row author knows `g` is available.
pub(crate) fn wrap_form(form: &str) -> String {
    format!(
        "structure def RejectedForm {{\n    let g = box(10mm, 10mm, 10mm)\n    let subject = {form}\n}}"
    )
}

/// The `(rejected, accepted)` rows of `chunk`'s blocks tagged byte-exactly
/// `tag` (```` ```reify-rejected ````, ```` ```reify-rejected-angle ````, …):
/// [`form_rows`] over each such fence.
pub(crate) fn rejected_form_rows(markdown: &str, tag: &str, chunk: &str) -> Vec<(String, String)> {
    tagged_fence_bodies(markdown, tag, chunk)
        .iter()
        .flat_map(|fence| form_rows(fence, &format!("{chunk}'s ```{tag} block")))
        .collect()
}

/// The trimmed `(rejected, accepted)` pairs of `block`, one per non-blank line
/// once `//` and `/* */` annotations are stripped. `label` names the block in a
/// panic: a chunk's fence, or an exemplar's commented anti-pattern block.
///
/// PANICS on a non-empty row that is not a pair, rather than skipping it. A
/// scraper that silently drops what it cannot parse is how a gate goes vacuous
/// while still looking like it is doing work.
pub(crate) fn form_rows(block: &str, label: &str) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = Vec::new();
    for line in strip_reify_comments(block).lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((rejected, accepted)) = line.split_once(ROW_SEPARATOR) else {
            panic!(
                "{label} has a row this scan cannot read: {line:?}. Every non-blank row must \
                 pair a rejected form with its accepted migration, separated by \
                 `{ROW_SEPARATOR}`, WHOLE ON ONE LINE — a wrapped row is invisible here. \
                 Annotate with `//` if a row needs prose."
            )
        };
        rows.push((rejected.trim().to_string(), accepted.trim().to_string()));
    }
    rows
}

/// `src` with its `//` and `/* */` annotations removed. Every other byte —
/// newlines included — is left exactly where it was, so a row still reads like
/// the chunk's own line in a panic message.
///
/// [`form_rows`]' one helper. A ```` ```reify-rejected ```` or
/// ```` ```reify-rejected-at-eval ```` row (`form --> form // note`) is not
/// Reify source, so no parser reads it, and its annotations are removed as
/// text. Handles both comment forms the grammar defines
/// (`tree-sitter-reify/grammar.js` `line_comment` / `block_comment`) and does
/// not strip inside a double-quoted string. `://` is deliberately NOT a comment
/// start, so a URL survives. A mis-tracked string can only cause a comment to
/// survive, never content to be dropped — i.e. it degrades to the un-stripped
/// behaviour, never past it.
fn strip_reify_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut in_string = false;

    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                '\\' => {
                    if let Some(escaped) = chars.next() {
                        out.push(escaped);
                    }
                }
                '"' => in_string = false,
                // An unterminated literal ends at the line break rather than
                // swallowing the rest of the input.
                '\n' => in_string = false,
                _ => {}
            }
            continue;
        }

        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            // `//` to end of line — but not the `//` in a `scheme://` URL.
            '/' if chars.peek() == Some(&'/') && !out.ends_with(':') => {
                chars.next();
                while chars.peek().is_some_and(|&n| n != '\n') {
                    chars.next();
                }
            }
            // `/* … */`, newlines preserved so line structure survives.
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev_star = false;
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                    }
                    if prev_star && n == '/' {
                        break;
                    }
                    prev_star = n == '*';
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// Assert `module_src` compiles clean, in `module_compile`'s one sense of the
/// word. The source is echoed in the panic, so a failing migration is fixable
/// without re-reading the chunk.
pub(crate) fn assert_module_compiles(chunk: &str, label: &str, module_src: &str) {
    if let Some(messages) = compile_module(module_src).rejection() {
        panic!(
            "{chunk} — {label}: expected this module to compile with zero Error \
             diagnostics, got:\n{}\n--- module source ---\n{module_src}\n--- end module source ---",
            ModuleCompile::rendered(&messages)
        );
    }
}

/// Compile one documented form and return its compile-layer Error messages. A
/// form that does not even PARSE panics: a rejected-forms row must be reify the
/// units gate rejects, never text the parser does.
pub(crate) fn error_messages(form: &str, chunk: &str) -> Vec<String> {
    match compile_module(&wrap_form(form)) {
        ModuleCompile::Clean => Vec::new(),
        ModuleCompile::SemanticErrors(messages) => messages,
        ModuleCompile::ParseRejected(messages) => panic!(
            "{chunk} documents `{form}`, but it does not parse:\n{}\nA row is a \
             call form the compile layer judges, so it must be well-formed reify.",
            ModuleCompile::rendered(&messages)
        ),
    }
}

/// One compile-layer slot kind's rejection contract: what its diagnostic says
/// right after the name of the slot it blames, and the migration hint it must
/// carry. The slot's dimension is the one axis on which the LENGTH and ANGLE
/// rejection blocks differ, so it is a parameter of
/// [`assert_rejected_as_documented`] rather than a second copy of it. Which
/// chunk documents the rows is not part of the contract: like every other
/// helper here, the assertion takes the chunk as its own argument.
pub(crate) struct SlotRejection {
    /// The phrase after the blamed slot's name; one of reify-test-support's
    /// `*_SLOT_DIAGNOSTIC_MARKER` constants, the one place tests spell it.
    pub(crate) marker: &'static str,
    /// The shared migration hint, one of `reify_core::units`' `*_MIGRATION_HINT`
    /// constants, asserted BY REFERENCE.
    pub(crate) hint: &'static str,
}

/// Assert `form` is REJECTED the way `chunk` promises: at least one Error,
/// whose message names the offending ARGUMENT of `slot`'s kind and carries
/// `slot`'s shared migration hint.
pub(crate) fn assert_rejected_as_documented(form: &str, chunk: &str, slot: &SlotRejection) {
    let SlotRejection { marker, hint } = slot;
    let messages = error_messages(form, chunk);

    assert!(
        !messages.is_empty(),
        "{chunk} documents `{form}` as REJECTED, but it compiles with ZERO Error \
         diagnostics. Either the gate regressed (a bare number is being accepted at a \
         dimension-checked position again) or the chunk is now teaching a form that is fine. The \
         chunk is served verbatim to the in-GUI assistant, so a stale rejection row sends a \
         designer to `fix` code that was never broken."
    );

    // (a) The message must NAME THE OFFENDING ARGUMENT — the token immediately
    //     before the slot's marker (` argument expects Length` / `… Angle`). A
    //     diagnostic that said only "wrong type somewhere" would satisfy a naive
    //     non-empty check while leaving an author with no idea which of six
    //     coordinates to fix.
    //
    //     THIS IS THE ONE DIAGNOSTIC-WORDING PIN IN THIS FILE, and it is a
    //     second-best: see `reify_test_support::LENGTH_SLOT_DIAGNOSTIC_MARKER`
    //     for why the phrase is not imported from the compile layer, and for the
    //     failure mode a rewording produces here.
    let named: Vec<(&String, &str)> = messages
        .iter()
        .filter_map(|m| named_slot_argument(m, marker).map(|arg| (m, arg)))
        .collect();
    assert!(
        !named.is_empty(),
        "{chunk} documents `{form}` as rejected at an argument slot whose diagnostic \
         carries `{marker}`, but no Error message contains it. If the gate is working and only \
         the WORDING moved, this test is what has to follow it — update the slot marker in \
         reify-test-support's diagnostics.rs, do not delete the row. Diagnostics seen: \
         {messages:?}"
    );
    for (message, arg) in &named {
        assert!(
            !arg.is_empty() && arg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "the rejection for `{form}` does not NAME the offending argument — read \
             {arg:?} out of {message:?}, which is not a bare identifier. The chunk promises the \
             diagnostic tells an author WHICH argument to dimension."
        );
    }

    // (b) The shared migration hint must be present. Asserted BY REFERENCE to
    //     the `reify_core::units` constant and never as a hardcoded string, so a
    //     wording change moves the constant, the compile layer, the eval layer
    //     and this test together — instead of leaving the chunk quoting wording
    //     that no longer ships.
    assert!(
        messages.iter().any(|m| m.contains(hint)),
        "the rejection for `{form}` carries no `{hint}` migration hint, which every rejection \
         at this slot kind promises and which the chunk quotes as the template. Diagnostics \
         seen: {messages:?}"
    );
}

// --- Scanner unit tests ------------------------------------------------------
//
// `rejected_form_rows`, `form_rows`, `strip_reify_comments`, `squash_whitespace`
// and `wrap_form` are this module's own hand-rolled text helpers, and every
// rejection assertion the chunk smoke files make is downstream of one of them.
// They are pinned DIRECTLY here rather than only through a chunk. The failure
// these guard against is self-concealing: a helper that quietly stopped
// extracting anything would leave every floor and sentinel in those files
// satisfied, because those are drawn from the same helpers' output.

/// The tag of the synthetic blocks below; no chunk carries it.
const SYNTHETIC_TAG: &str = "reify-rejected-synthetic";

/// What the synthetic inputs below are called in a failure message, in place
/// of a chunk path.
const SYNTHETIC_CHUNK: &str = "rejected_forms.rs synthetic input";

#[test]
fn strip_reify_comments_leaves_ordinary_source_untouched() {
    let src = "structure def S {\n    let g = box(1mm, 2mm, 3mm)\n}";
    assert_eq!(strip_reify_comments(src), src);
}

#[test]
fn strip_reify_comments_keeps_a_url_intact() {
    // `//` after a URL scheme is not a comment start, so a row quoting a URL
    // keeps it.
    let src = "see https://example.test/clearance for more";
    assert_eq!(strip_reify_comments(src), src);
}

#[test]
fn strip_reify_comments_leaves_a_double_slash_inside_a_string_literal() {
    let src = r#"let m1 = body(m0, "a//b", fixed()) // drop me"#;
    assert_eq!(
        strip_reify_comments(src),
        r#"let m1 = body(m0, "a//b", fixed()) "#
    );
}

#[test]
fn strip_reify_comments_removes_a_block_comment_and_preserves_line_count() {
    let src = "let a = box(1mm, 1mm, 1mm)\n/* two\n   lines */\nlet b = sphere(1mm)";
    let out = strip_reify_comments(src);
    assert_eq!(
        out.lines().count(),
        src.lines().count(),
        "line structure must survive so panic messages still line up with the chunk"
    );
    assert!(
        !out.contains("two"),
        "block-comment body must be gone: {out:?}"
    );
    assert!(
        out.contains("sphere(1mm)"),
        "code after the comment must survive"
    );
}

/// A row missing its `-->` separator PANICS rather than being skipped.
///
/// The documented safety property of [`form_rows`] — "a scraper that silently
/// drops what it cannot parse is how a gate goes vacuous while still looking
/// like it is doing work" — asserted through the fenced wrapper
/// [`rejected_form_rows`], which delegates each fence to it. Without this
/// control that property is only prose: a `continue` in place of the `panic!`
/// would make a malformed row invisible, and every floor in the smoke files
/// would still be satisfied by the well-formed rows around it.
#[test]
#[should_panic(expected = "has a row this scan cannot read")]
fn rejected_form_rows_panics_on_a_row_missing_its_separator() {
    let markdown = format!("```{SYNTHETIC_TAG}\nbox(0, 0, 0)\n```\n");
    let _ = rejected_form_rows(&markdown, SYNTHETIC_TAG, SYNTHETIC_CHUNK);
}

/// The same no-silent-drop property, pinned at [`form_rows`]' own seam: an
/// unfenced block (an exemplar's uncommented anti-pattern block) with a row
/// missing its `-->` separator PANICS rather than being skipped.
#[test]
#[should_panic(expected = "has a row this scan cannot read")]
fn form_rows_panics_on_an_unfenced_row_missing_its_separator() {
    let _ = form_rows("box(0, 0, 0)\n", SYNTHETIC_CHUNK);
}

/// A well-formed synthetic block scrapes to trimmed `(rejected, accepted)`
/// pairs, and `//` annotations are not mistaken for rows.
///
/// The POSITIVE half of the control above: `#[should_panic]` alone would still
/// pass if the scraper panicked on everything.
#[test]
fn rejected_form_rows_pairs_the_two_columns_and_ignores_annotations() {
    let markdown = format!(
        "```{SYNTHETIC_TAG}\n// an annotation, not a row\nbox(0, 0, 0)  {ROW_SEPARATOR}  box(0mm, 0mm, 0mm)\n```\n"
    );
    assert_eq!(
        rejected_form_rows(&markdown, SYNTHETIC_TAG, SYNTHETIC_CHUNK),
        vec![("box(0, 0, 0)".to_string(), "box(0mm, 0mm, 0mm)".to_string())]
    );
}

/// `form_rows` pairs a block that is not a fence — an exemplar's uncommented
/// anti-pattern block — directly, with its annotations stripped and blank lines
/// skipped, so a caller with no markdown around its rows reads them the same way.
#[test]
fn form_rows_pairs_a_non_fenced_block_directly() {
    let block = format!(
        "rotate(g, dir(0, 0, 1), 45)  {ROW_SEPARATOR}  rotate(g, dir(0, 0, 1), 45deg) // a note\n\
         \n\
         box(0, 0, 0) {ROW_SEPARATOR} box(0mm, 0mm, 0mm)\n"
    );
    assert_eq!(
        form_rows(&block, SYNTHETIC_CHUNK),
        vec![
            (
                "rotate(g, dir(0, 0, 1), 45)".to_string(),
                "rotate(g, dir(0, 0, 1), 45deg)".to_string()
            ),
            ("box(0, 0, 0)".to_string(), "box(0mm, 0mm, 0mm)".to_string()),
        ]
    );
}

/// `squash_whitespace` equates the spellings a doc author may legitimately
/// choose, and still distinguishes different forms.
///
/// The second assertion is what stops the fix for the over-strict comparison
/// from over-correcting into a check that passes on any row at all.
#[test]
fn squash_whitespace_equates_respacings_but_not_different_forms() {
    let form = "box(0, 0, 0)";
    for spelling in ["box(0,0,0)", "box( 0, 0, 0 )", "box(0,\n0,\t0)"] {
        assert_eq!(
            squash_whitespace(spelling),
            squash_whitespace(form),
            "`{spelling}` is the same row as `{form}`, respaced"
        );
    }
    assert_ne!(
        squash_whitespace("box(0mm, 0mm, 0mm)"),
        squash_whitespace(form)
    );
}

/// `wrap_form` really BINDS `g`, which is the precondition every documented row
/// naming `g` depends on.
///
/// Asserted through the compiler, not by string match: a wrapper that emitted a
/// module where `g` was undefined would make `mirror(g, …)` "reject" for name
/// resolution rather than for the units gate, and
/// `documented_rejected_forms_are_actually_rejected` would pass for entirely the
/// wrong reason. The dimensioned form must compile CLEAN for that to be ruled
/// out.
#[test]
fn wrap_form_binds_g_so_a_row_naming_it_compiles_clean() {
    assert_module_compiles(
        SYNTHETIC_CHUNK,
        "wrap_form unit test: a dimensioned form referencing `g`",
        &wrap_form("mirror(g, point3(0mm, 0mm, 0mm), dir(1, 0, 0))"),
    );
}
