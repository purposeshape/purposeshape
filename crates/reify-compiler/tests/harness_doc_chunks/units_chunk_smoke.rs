//! Compile-smoke + registry test for the "units" language-reference chunk
//! (`crates/reify-mcp/src/tools/chunks/units.md`), served to the in-GUI
//! assistant via `reify_language_reference`.
//!
//! Reads units.md through the binary's shared scanners rather than scanners of
//! its own: fences through `chunk_markdown.rs`'s `tagged_fence_bodies`, cites
//! through `chunk_cite_gate.rs`'s `assert_cited_paths_resolve`, the call names
//! of its ```` ```reify ```` fences through `doc_forms.rs`'s AST walk
//! (`fence_call_forms` / `callee_names`), and their registry through
//! `callable_registries.rs`. What "compiles clean" means is
//! `module_compile.rs`'s; `fence_call_forms` holds every ```` ```reify ```` fence
//! of the "Dimensioned Geometry Arguments" section to a shape stricter than
//! that — see its doc. The chunk's construction-boundary fences are
//! `construction_boundary_chunk_smoke.rs`'s.
//!
//! What this file DOES own is the handful of helpers no sibling has a use for —
//! `assert_module_compiles`, `rejected_form_rows`, `strip_reify_comments`,
//! `wrap_form`, `squash_whitespace` — the last four pinned directly by the
//! "Scanner unit tests" block at the bottom. Reading the blamed slot out of a
//! slot rejection is `reify_test_support::named_slot_argument` (whose LENGTH
//! form, `named_length_argument`, is shared with reify-lsp's box-signature
//! differential), unit-tested where it lives.
//!
//! # What this file guards
//!
//! units.md acquired a "Dimensioned Geometry Arguments" section in task 5759 —
//! the intent-level statement of the LENGTH gate that PRD
//! `docs/prds/v0_6/units-length-gate-completion.md` landed across the compile
//! layer (`reify-compiler::builtin_signatures`, task #5750) and the eval layer
//! (`reify-eval::geometry_ops`, task #5744). An author asking "what units do
//! geometry arguments take?" lands on this chunk, so what it says must be what
//! the compiler does.
//!
//! Three properties are pinned, each by feeding CHUNK-DERIVED BYTES to the real
//! compiler or to a live name registry:
//!
//! 1. The section's ```` ```reify ````-tagged fences CALL the migration idiom's
//!    sentinel forms (`units_reify_fences_call_the_migration_idiom_sentinels`), and the
//!    fence gate compiles every such fence with zero `Severity::Error` — so the
//!    documented migration idiom is something the compiler actually accepts.
//! 2. Every call NAME in the section's fences is a real registry entry
//!    (`documented_call_names_in_units_chunk_are_real_registry_entries`) — the
//!    phantom-signature direction that cost live probe cycles in the 2026-07-24
//!    language review (tasks #5347 / #5364).
//! 3. Every form the chunk documents as REJECTED is actually rejected, with the
//!    shared migration hint (`documented_rejected_forms_are_actually_rejected`).
//!
//! The angle rule's section, opened by `<!-- ANGLE-ARGS-SECTION -->` (task
//! 5790; split out into angles.md, topic `angles`, to keep units.md under the
//! per-topic retrieval ceiling), is held to the same three properties at the ANGLE slot — its
//! ```` ```reify-rejected-angle ```` rows through the same rejection assertion,
//! parameterised by `SlotRejection` — plus one more: every diagnostic line it
//! quotes is one the compiler emits for those rows
//! (`quoted_angle_diagnostic_is_one_the_compiler_emits`). The torque section,
//! opened by `<!-- TORQUE-SECTION -->`, is held to that same scrape rule for
//! the energy/torque diagnostics it quotes beside its ```` ```reify-invalid ````
//! sample
//! (`torque_energy_diagnostics_quoted_in_the_chunk_are_what_the_compiler_prints`).
//!
//! # What is NOT established
//!
//! THE CANONICAL SCOPE STATEMENT FOR THIS FILE — test docstrings point back here.
//!
//! - **No prose is pinned.** Nothing here matches a sentence, a heading, or an
//!   ordering. The only structural pins are the byte-exact fence info strings
//!   (```` ```reify ```` / ```` ```reify-rejected ```` /
//!   ```` ```reify-rejected-angle ```` / ```` ```text ````), the
//!   one-cite-per-line format, the inert HTML-comment markers that open a
//!   region (`<!-- ANGLE-ARGS-SECTION -->`), and the `<!-- LENGTH-ARGS-XREF -->`
//!   marker with the backticked topic its region must name, all of which are
//!   house convention precisely so the surrounding wording stays free to change.
//!   A quoted ```` ```text ```` line is compared to what the compiler emits,
//!   never to a string written here.
//! - **Compile-acceptance is a parse/shape/slot result, not a full signature
//!   check.** A `structure def` body types an unresolved call from its FIRST
//!   argument's `result_type`, so an unknown call NAME is not itself an error —
//!   which is why property 2 above exists as a separate registry assertion
//!   rather than being folded into the fence compile.
//! - **Where `reify check` stops on these forms is NOT pinned here.** It is a
//!   CLI-level property; this harness compiles in-process and never runs the
//!   binary. It is pinned at the CLI seam by
//!   crates/reify-cli/tests/harness_cli_check/cli_check_bare_length_exit.rs, which the
//!   chunk cites, and `cited_test_paths_in_the_units_chunk_resolve` checks that
//!   those cites resolve.

use std::collections::BTreeSet;
use std::path::Path;

use reify_core::NAMED_DIMENSIONS;
use reify_core::units::{ANGLE_MIGRATION_HINT, LENGTH_MIGRATION_HINT};
use reify_test_support::{
    ANGLE_SLOT_DIAGNOSTIC_MARKER, LENGTH_SLOT_DIAGNOSTIC_MARKER, named_slot_argument,
};

use crate::callable_registries::{phantom_name_panic, registry_family};
use crate::chunk_cite_gate::assert_cited_paths_resolve;
use crate::chunk_io::{ANGLES_CHUNK_PATH, GEOMETRY_CHUNK_PATH, UNITS_CHUNK_PATH, read_chunk};
use crate::chunk_markdown::{section_body, tagged_fence_bodies};
use crate::doc_forms::{callee_names, fence_call_forms, span_callee, unfenced_code_spans};
use crate::module_compile::{ModuleCompile, compile_module};

/// Info string of the fences that MUST compile clean.
const REIFY_TAG: &str = "reify";

/// Info string of the rejected-forms block. DELIBERATELY NOT `reify`.
///
/// The fence gate compiles every fence tagged byte-exactly ```` ```reify ```` and
/// asserts ZERO `Severity::Error` per fence, so a deliberately-invalid
/// form inside a ```` ```reify ```` fence would fail the compile gate — and the
/// failure would read as "the documented migration does not compile", which is
/// the opposite of what is wrong. Any other explicit tag is exempt by the same
/// convention the repo-wide fence gate specifies
/// (`docs/prds/v0_6/doc-chunk-truth-enforcement.md`: any other explicit tag ->
/// exempt), so this is both safe today and forward-compatible.
const REJECTED_TAG: &str = "reify-rejected";

/// Separator between a rejected form and its accepted migration, on one row.
///
/// `-->` and not `=>`: `=>` is Reify match-arm syntax and would be ambiguous
/// inside a form, whereas `-->` cannot occur in either column.
const ROW_SEPARATOR: &str = "-->";

/// Info string of the block listing forms the COMPILE layer does not see.
///
/// A separate block, not a column of the first one, because the two carry
/// OPPOSITE compile-layer assertions: the forms in `REJECTED_TAG` must produce
/// an Error, and the forms here must produce NONE. Merging them would need a
/// per-row marker the scraper reads, which is a wording pin on the chunk; two
/// byte-exact tags cost the same and stay inert.
const EVAL_ONLY_TAG: &str = "reify-rejected-at-eval";

/// Minimum rows the eval-only block must carry. The exact live set: `helix`,
/// `polygon` and `mirror`, whose bare arguments no compile-layer LENGTH slot
/// sees.
///
/// WAS 3. `mirror` was the third until its arity-7 pivot triple gained a
/// compile-layer LENGTH slot (`builtin_signatures.rs`, `#5662`); this test's own
/// panic message is what demanded the row move to the ```` ```reify-rejected ````
/// block, and the floor came down with it in the same commit. That is the
/// intended lifecycle of this constant, NOT a "lower it to go green" — every
/// remaining row is still an exact, named member. Raise it again only by adding
/// a row; lower it again only by moving one to the compile-layer block.
///
/// WAS 2, raised when direction-typing ι-a replaced the arity-7 `mirror` with
/// `mirror(g, point3(..), dir(..))`. No slot kind describes a point, so the
/// `point3` origin is gated only at build and its row moved back here.
const MINIMUM_EVAL_ONLY_ROWS: usize = 3;

/// Minimum rows the rejected-forms block must carry, and the anti-vacuity floor.
///
/// The EXACT set the chunk is required to document, not a round number under it:
/// bare dimensions, the D1 bare-zero row, a `translate` row and a modify-op
/// (`fillet`) row. At a lower floor any one of those could be deleted while this
/// still passed — the regression these floors exist to catch. Raise it with the
/// block; never lower it to go green.
///
/// WAS 4, raised when `mirror` moved here from the eval-only block, and WAS 5
/// until it moved back (see [`MINIMUM_EVAL_ONLY_ROWS`]).
const MINIMUM_REJECTED_ROWS: usize = 4;

/// The bare-zero form PRD decision D1 refuses to special-case. Pinned by name so
/// deleting that row from the chunk is RED at the doc surface, not merely
/// untested.
///
/// Compared WHITESPACE-INSENSITIVELY (see [`squash_whitespace`]) — the claim is
/// "the D1 row is still there", never "it is spelled with this spacing".
const BARE_ZERO_FORM: &str = "box(0, 0, 0)";

/// `s` with EVERY whitespace character removed, so two spellings of the same
/// call form compare equal.
///
/// Not `split_whitespace().join(" ")`, which only collapses RUNS and so still
/// distinguishes `box(0, 0, 0)` from the equally-valid `box(0,0,0)`. A doc edit
/// to the tighter spelling would then fail with "the chunk no longer documents
/// `box(0, 0, 0)`", sending the reader hunting for a row that is in fact still
/// there — a false negative dressed as a deletion.
fn squash_whitespace(s: &str) -> String {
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
fn wrap_form(form: &str) -> String {
    format!(
        "structure def RejectedForm {{\n    let g = box(10mm, 10mm, 10mm)\n    let subject = {form}\n}}"
    )
}

/// The `(rejected, accepted)` rows of the ```` ```reify-rejected ```` block.
///
/// PANICS on a non-empty row that is not a pair, rather than skipping it. A
/// scraper that silently drops what it cannot parse is how a gate goes vacuous
/// while still looking like it is doing work.
fn rejected_form_rows(markdown: &str, tag: &str, chunk: &str) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = Vec::new();

    for fence in tagged_fence_bodies(markdown, tag, chunk) {
        for line in strip_reify_comments(&fence).lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Some((rejected, accepted)) = line.split_once(ROW_SEPARATOR) else {
                panic!(
                    "{chunk}'s ```{tag} block has a row this scan cannot \
                     read: {line:?}. Every non-blank row must pair a rejected form with its \
                     accepted migration, separated by `{ROW_SEPARATOR}`, WHOLE ON ONE LINE — a \
                     wrapped row is invisible here. Annotate with `//` if a row needs prose."
                )
            };
            rows.push((rejected.trim().to_string(), accepted.trim().to_string()));
        }
    }
    rows
}

/// `src` with its `//` and `/* */` annotations removed. Every other byte —
/// newlines included — is left exactly where it was, so a row still reads like
/// the chunk's own line in a panic message.
///
/// [`rejected_form_rows`]' one helper. A ```` ```reify-rejected ```` or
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
fn assert_module_compiles(chunk: &str, label: &str, module_src: &str) {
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
fn error_messages(form: &str, chunk: &str) -> Vec<String> {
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
/// [`assert_rejected_as_documented`] rather than a second copy of it.
struct SlotRejection {
    /// The chunk whose rejected-forms block this slot kind's rows live in.
    chunk: &'static str,
    /// The phrase after the blamed slot's name; one of reify-test-support's
    /// `*_SLOT_DIAGNOSTIC_MARKER` constants, the one place tests spell it.
    marker: &'static str,
    /// The shared migration hint, one of `reify_core::units`' `*_MIGRATION_HINT`
    /// constants, asserted BY REFERENCE.
    hint: &'static str,
}

/// The LENGTH slot: the ```` ```reify-rejected ```` block's contract.
const LENGTH_SLOT: SlotRejection = SlotRejection {
    chunk: UNITS_CHUNK_PATH,
    marker: LENGTH_SLOT_DIAGNOSTIC_MARKER,
    hint: LENGTH_MIGRATION_HINT,
};

/// The ANGLE slot: the ```` ```reify-rejected-angle ```` block's contract.
const ANGLE_SLOT: SlotRejection = SlotRejection {
    chunk: ANGLES_CHUNK_PATH,
    marker: ANGLE_SLOT_DIAGNOSTIC_MARKER,
    hint: ANGLE_MIGRATION_HINT,
};

/// Assert `form` is REJECTED the way the chunk promises: at least one Error,
/// whose message names the offending ARGUMENT of `slot`'s kind and carries
/// `slot`'s shared migration hint.
fn assert_rejected_as_documented(form: &str, slot: &SlotRejection) {
    let SlotRejection {
        chunk,
        marker,
        hint,
    } = slot;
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

/// The heading that opens units.md's geometry-argument section, the subject of
/// the two fence-walk tests below.
const GEOMETRY_ARGS_SECTION: &str = "## Dimensioned Geometry Arguments";

/// [`GEOMETRY_ARGS_SECTION`]'s title, as failure messages name the section.
fn geometry_args_title() -> &'static str {
    GEOMETRY_ARGS_SECTION.trim_start_matches("## ")
}

/// units.md's [`GEOMETRY_ARGS_SECTION`], as failure messages name it.
fn geometry_args_label() -> String {
    format!("{UNITS_CHUNK_PATH} § {}", geometry_args_title())
}

/// The distinct callee names of the ```` ```reify ```` fences in the units.md
/// section opened by `opener` (a heading line or an HTML-comment marker), read
/// through [`section_body`]; `title` and `label` name that section in failure
/// messages.
fn section_fence_callee_names(chunk: &str, opener: &str, title: &str, label: &str) -> Vec<String> {
    let section = section_body(&read_chunk(chunk), opener, chunk, title);
    callee_names(&fence_call_forms(&section, label))
}

/// The distinct callee names of the ```` ```reify ```` fences in
/// [`GEOMETRY_ARGS_SECTION`].
fn geometry_args_fence_callee_names() -> Vec<String> {
    section_fence_callee_names(
        UNITS_CHUNK_PATH,
        GEOMETRY_ARGS_SECTION,
        geometry_args_title(),
        &geometry_args_label(),
    )
}

/// Every form units.md's migration idiom turns on is CALLED, in parsed code, by
/// one of the ```` ```reify ```` fences in [`GEOMETRY_ARGS_SECTION`].
///
/// That is what makes the idiom compile-verified: the fence gate
/// (`fence_gate.rs::every_reify_tagged_fence_compiles_clean`) compiles every
/// bare ```` ```reify ```` fence of every chunk VERBATIM, and its
/// `REIFY_FENCE_FLOORS` entry for units.md, held EXACT, is the one floor on how
/// many there are. This test owns only the per-form half: a fence that silently
/// stopped calling a sentinel would leave that gate green. The sentinel set is
/// its own anti-vacuity.
///
/// units.md had NO fence gate at all before task 5759: all of its fences were
/// untagged, so the only test that read the chunk was
/// `angle_crossings_diagnostics_smoke.rs`'s single `contains` on a parse
/// diagnostic. The migration idiom the chunk now teaches — dimension every
/// length-semantic geometry argument — is the kind of claim a designer copies
/// verbatim, so it is compiled rather than left as prose.
///
/// SCOPE — see "What is NOT established" in the module doc. This is a
/// call-presence guard, not a signature pin; the registry half is
/// `documented_call_names_in_units_chunk_are_real_registry_entries`.
#[test]
fn units_reify_fences_call_the_migration_idiom_sentinels() {
    // Sentinels, read off the fences' parsed AST, so a call written only in a
    // `//` annotation or a string literal never counts. `box` is the primitive
    // whose bare-number rejection is the chunk's headline example; `mirror` is
    // the form that carries BOTH halves of the rule in one call (dimensioned
    // origin, bare normal components), so losing it would quietly retire the only
    // fence-verified demonstration that the legitimately-bare tail really is
    // accepted.
    let called = geometry_args_fence_callee_names();
    let section = geometry_args_label();
    for sentinel in ["box", "mirror"] {
        assert!(
            called.iter().any(|name| name == sentinel),
            "anti-vacuity: no ```{REIFY_TAG} fence in {section} calls `{sentinel}` — the \
             documented migration idiom is no longer compile-verified, so a form the compiler \
             outright rejects could ship as the recommended fix. The scan matches the info string \
             BYTE-EXACTLY, so a bare ``` fence or a ```reify-rejected fence is invisible to it. \
             (A call form mentioned only in a fence's `//` annotation does not count; it is never \
             compiled.) Fence call names: {called:?}"
        );
    }
}

/// Names units.md's fences may call that are in none of the reachable registries,
/// each with its justification.
///
/// The migration idiom's `box`, `mirror` and `translate` are all
/// `GEOMETRY_FUNCTION_NAMES` entries, and `mirror`'s `dir` normal a
/// `DATUM_CONSTRUCTOR_NAMES` one; `mirror`'s origin is built with the
/// constructor below, which is real but unreachable from `reify_compiler`'s
/// crate root (see `CALLABLE_NAME_REGISTRIES`). An entry here is a CLAIM that a
/// name is real-but-unreachable, so write why next to it.
const UNITS_FENCE_NAME_ALLOWLIST: &[&str] = &[
    // `math_signatures::MATH_CONSTRUCTION_NAMES`, a private module.
    "point3",
];

/// Every call name in the ```` ```reify ```` fences of units.md's
/// [`GEOMETRY_ARGS_SECTION`] must be a REAL registry entry.
///
/// This is the load-bearing half of the chunk's claim. The fence compile gate
/// above establishes much less than it looks like it does: a `structure def`
/// body types an unresolved call from its FIRST argument's `result_type`, so an
/// unknown call NAME is not itself an error and a phantom constructor can
/// compile perfectly clean. Registry membership is what actually closes that
/// direction — the failure mode that cost live probe cycles in the 2026-07-24
/// language review, where geometry.md documented `rotate(geo, axis, angle)` and
/// `translate(geo, vector)` at signatures the compiler had never been shown
/// (tasks #5347 / #5364).
///
/// A phantom in THIS chunk would be worse than one in the geometry chunk,
/// because the whole point of the section is to be the form an author copies
/// when their bare-number call was just rejected.
///
/// SCOPE — NAMES only; see "What is NOT established" in the module doc.
#[test]
fn documented_call_names_in_units_chunk_are_real_registry_entries() {
    let names = geometry_args_fence_callee_names();
    let section = geometry_args_label();

    // Anti-vacuity. An emptied scan — the ```reify tag dropped, or the fence
    // rewritten as prose or into a form with no calls — would otherwise iterate
    // zero times and pass while protecting nothing.
    assert!(
        !names.is_empty(),
        "no call names were extracted from the ```{REIFY_TAG} fences of {section} — the \
         registry check has nothing to verify and gives NO protection. Either the fence tag was \
         dropped, or the migration idiom was rewritten without call forms."
    );
    // The two sentinels are the same pair the compile gate uses, so the two
    // guards cannot disagree about which forms the chunk is supposed to teach.
    // Asserted on the parsed CALL NAMES rather than on raw text, so a call form
    // demoted to a comment fails here as well as there.
    for sentinel in ["box", "mirror"] {
        assert!(
            names.iter().any(|n| n == sentinel),
            "no ```{REIFY_TAG} fence in {section} CALLS `{sentinel}` — the migration \
             idiom no longer demonstrates the form it is supposed to. Names seen: {names:?}"
        );
    }

    for name in &names {
        assert!(
            registry_family(name).is_some() || UNITS_FENCE_NAME_ALLOWLIST.contains(&name.as_str()),
            "{}",
            phantom_name_panic(
                UNITS_CHUNK_PATH,
                &format!(
                    "the ```reify fences of its `{}` section",
                    geometry_args_title()
                ),
                name
            )
        );
    }
}

/// Every form units.md documents as REJECTED must actually be rejected.
///
/// The chunk's central claim is a NEGATIVE one — "this is rejected" — and a
/// negative claim is exactly what a compile gate cannot check, because the
/// offending form must never enter the zero-Error fence scan. This test closes
/// that half: it scrapes the documented rows and runs the real compiler over
/// both columns, so the table is executable rather than asserted.
///
/// Three properties per row, all over CHUNK-DERIVED BYTES:
///   - the rejected column really produces at least one `Severity::Error`;
///   - the message NAMES the offending argument, and carries
///     `reify_core::units::LENGTH_MIGRATION_HINT` (PRD decision D9);
///   - the accepted column really compiles CLEAN, so a migration that stopped
///     working cannot sit in the chunk as advice.
///
/// The third is what makes a stale table RED in both directions. A rejection
/// test alone would stay green while the recommended fix rotted.
#[test]
fn documented_rejected_forms_are_actually_rejected() {
    let markdown = read_chunk(UNITS_CHUNK_PATH);
    let rows = rejected_form_rows(&markdown, REJECTED_TAG, UNITS_CHUNK_PATH);

    // Anti-vacuity #1: the floor. Without it, deleting the block (or retagging
    // it) empties the scan and the loop below iterates zero times — GREEN,
    // protecting nothing.
    assert!(
        rows.len() >= MINIMUM_REJECTED_ROWS,
        "only {} rejected-form row(s) scraped from {UNITS_CHUNK_PATH} — expected at least \
         {MINIMUM_REJECTED_ROWS}. Either the ```{REJECTED_TAG} block was deleted or retagged \
         (the info string is matched BYTE-EXACTLY), or a row was removed while the prose still \
         claims the form is rejected. Rows seen: {rows:?}",
        rows.len()
    );

    // Anti-vacuity #2: the POSITIVE control, through the same helper. An
    // over-eager assertion — or a `wrap_form` that produced garbage — would make
    // every form `reject` and pass the loop below for a reason that has nothing
    // to do with the units gate.
    assert_module_compiles(
        UNITS_CHUNK_PATH,
        "positive control for the rejected-forms scan",
        &wrap_form("box(20mm, 20mm, 10mm)"),
    );

    for (rejected, accepted) in &rows {
        assert_ne!(
            rejected, accepted,
            "{UNITS_CHUNK_PATH} has a rejected-forms row whose two columns are IDENTICAL, so it \
             teaches no migration and would pass any assertion trivially"
        );
        assert_rejected_as_documented(rejected, &LENGTH_SLOT);
        assert_module_compiles(
            UNITS_CHUNK_PATH,
            &format!("accepted migration for `{rejected}`"),
            &wrap_form(accepted),
        );
    }
}

/// PRD decision D1, pinned at the doc surface: bare `0` is not special-cased.
///
/// Its own test rather than one row of the loop above, because it is the row an
/// author is most likely to think is an oversight and delete — a zero length
/// "obviously" needs no unit. Both halves are asserted: that the chunk still
/// DOCUMENTS the form, and that the compiler still rejects it. Either one alone
/// rots — a table row nothing executes, or an executable claim nothing documents.
///
/// The eval-layer twin is
/// crates/reify-eval/tests/harness_geometry/primitive_profile_length_units_e2e.rs::bare_zero_box_dimensions_are_not_special_cased
#[test]
fn bare_zero_is_not_special_cased() {
    let markdown = read_chunk(UNITS_CHUNK_PATH);
    let rows = rejected_form_rows(&markdown, REJECTED_TAG, UNITS_CHUNK_PATH);

    // WHITESPACE-INSENSITIVE on both sides: `box(0,0,0)` and `box( 0, 0, 0 )` are
    // the same row, and what is pinned is the row's PRESENCE, not its spacing.
    assert!(
        rows.iter()
            .any(|(rejected, _)| squash_whitespace(rejected) == squash_whitespace(BARE_ZERO_FORM)),
        "{UNITS_CHUNK_PATH}'s ```{REJECTED_TAG} block no longer documents `{BARE_ZERO_FORM}` \
         (compared ignoring all whitespace, so this is a real deletion and not a respacing). \
         PRD decision D1 is that bare `0` gets NO special case, and it is the one an author \
         assumes is exempt, so it is the row the table most needs. Rows seen: {rows:?}"
    );

    assert_rejected_as_documented(BARE_ZERO_FORM, &LENGTH_SLOT);
}

/// Info string of the ANGLE rejected-forms block. A tag of its own, not rows of
/// the ```` ```reify-rejected ```` block: [`rejected_form_rows`] selects by
/// byte-exact tag across the WHOLE chunk, so an angle row in the LENGTH block
/// would be held to the LENGTH slot's marker and hint and fail for the wrong
/// reason. Exempt from the fence gate's zero-Error scan for the reason
/// [`REJECTED_TAG`] states.
const ANGLE_REJECTED_TAG: &str = "reify-rejected-angle";

/// The line under angles.md's angle-argument heading that opens its region, so
/// the heading's wording stays free to change.
const ANGLE_ARGS_MARKER: &str = "<!-- ANGLE-ARGS-SECTION -->";

/// What [`ANGLE_ARGS_MARKER`]'s region is called in a failure message.
const ANGLE_ARGS_TITLE: &str = "Writing an Angle";

/// angles.md's angle-argument region, as failure messages name it.
fn angle_args_label() -> String {
    format!("{ANGLES_CHUNK_PATH} § {ANGLE_ARGS_TITLE}")
}

/// The body of angles.md's angle-argument region, from [`ANGLE_ARGS_MARKER`] to
/// the next `## ` heading. Panics, naming the marker, when it is absent.
fn angle_args_region() -> String {
    section_body(
        &read_chunk(ANGLES_CHUNK_PATH),
        ANGLE_ARGS_MARKER,
        ANGLES_CHUNK_PATH,
        ANGLE_ARGS_TITLE,
    )
}

/// Minimum rows the ```` ```reify-rejected-angle ```` block must carry.
///
/// The EXACT set the chunk is required to document, one row per gated
/// position family: `rotate`, `rotate_around`, `revolve`, `arc` (both angles
/// and the bare `0`), the 4-arg `draft`, `circular_pattern` (whose bare number
/// was once read as degrees), a directional selector (`faces_by_normal`) and
/// an edge-class selector (`top_edges`). At a lower floor one family's row
/// could be deleted while this still passed. Raise it with the block; never
/// lower it to go green. [`ANGLE_GATED_CALLEES`] pins WHICH families.
const MINIMUM_REJECTED_ANGLE_ROWS: usize = 8;

/// Every call whose angle position units.md documents as rejecting a bare
/// number must open some row of the ```` ```reify-rejected-angle ```` block,
/// so the rule's position list is executable rather than prose. One
/// directional selector and one edge-class selector stand for their families,
/// since each family shares one `angle_arg` arm in `builtin_signatures.rs`.
const ANGLE_GATED_CALLEES: &[&str] = &[
    "rotate",
    "rotate_around",
    "revolve",
    "arc",
    "draft",
    "circular_pattern",
    "faces_by_normal",
    "top_edges",
];

/// The `(rejected, accepted)` rows of angles.md's
/// ```` ```reify-rejected-angle ```` block.
fn angle_rejected_rows() -> Vec<(String, String)> {
    rejected_form_rows(
        &read_chunk(ANGLES_CHUNK_PATH),
        ANGLE_REJECTED_TAG,
        ANGLES_CHUNK_PATH,
    )
}

/// Every form angles.md documents as a REJECTED bare angle must actually be
/// rejected at an ANGLE slot, and its dimensioned migration must compile clean.
///
/// The angle twin of [`documented_rejected_forms_are_actually_rejected`],
/// through the same helpers: the rejected column must produce an Error that
/// names its ANGLE argument and carries
/// `reify_core::units::ANGLE_MIGRATION_HINT`, and the accepted column must
/// compile CLEAN. It also holds the block to cover every gated producer and
/// selector family in [`ANGLE_GATED_CALLEES`], so the chunk's position list
/// cannot silently lose a position's executable row.
///
/// SCOPE — see "What is NOT established" in the module doc. Where `reify check`
/// stops on these forms is a CLI property this harness never observes.
#[test]
fn documented_bare_angle_forms_are_actually_rejected() {
    let rows = angle_rejected_rows();

    assert!(
        rows.len() >= MINIMUM_REJECTED_ANGLE_ROWS,
        "only {} bare-angle row(s) scraped from {ANGLES_CHUNK_PATH} — expected at least \
         {MINIMUM_REJECTED_ANGLE_ROWS}. Either the ```{ANGLE_REJECTED_TAG} block was deleted \
         or retagged (the info string is matched BYTE-EXACTLY), or a row was removed while \
         the angle rule still names its position. Rows seen: {rows:?}",
        rows.len()
    );

    // The POSITIVE control, through the same helper: a wrapper that produced
    // garbage would make every row "reject" for a reason unrelated to angles.
    assert_module_compiles(
        ANGLES_CHUNK_PATH,
        "positive control for the bare-angle scan",
        &wrap_form("rotate(g, dir(0, 0, 1), 45deg)"),
    );

    for (rejected, accepted) in &rows {
        assert_ne!(
            rejected, accepted,
            "{ANGLES_CHUNK_PATH} has a bare-angle row whose two columns are IDENTICAL, so it \
             teaches no migration and would pass any assertion trivially"
        );
        assert_rejected_as_documented(rejected, &ANGLE_SLOT);
        assert_module_compiles(
            ANGLES_CHUNK_PATH,
            &format!("accepted migration for `{rejected}`"),
            &wrap_form(accepted),
        );
    }

    let row_callees: BTreeSet<&str> = rows
        .iter()
        .filter_map(|(rejected, _)| span_callee(rejected))
        .collect();
    for callee in ANGLE_GATED_CALLEES {
        assert!(
            row_callees.contains(callee),
            "{ANGLES_CHUNK_PATH}'s ```{ANGLE_REJECTED_TAG} block has no row calling \
             `{callee}(…)`, so the angle position the rule names for `{callee}` has no \
             executable rejection behind it. Add the bare form `-->` its dimensioned twin. \
             Row callees seen: {row_callees:?}"
        );
    }
}

/// Every call name in the ```` ```reify ```` fences of angles.md's angle region
/// must be a REAL registry entry — the phantom-name direction
/// [`documented_call_names_in_units_chunk_are_real_registry_entries`] closes
/// for the length section, applied to the section an author copies when a bare
/// angle was just rejected. The fence gate compiles these fences, but a
/// `structure def` body types an unknown call from its first argument, so the
/// compile alone cannot catch a phantom name.
///
/// SCOPE — NAMES only; see "What is NOT established" in the module doc.
#[test]
fn angle_section_fences_call_only_registry_names() {
    let label = angle_args_label();
    let names = section_fence_callee_names(
        ANGLES_CHUNK_PATH,
        ANGLE_ARGS_MARKER,
        ANGLE_ARGS_TITLE,
        &label,
    );

    assert!(
        !names.is_empty(),
        "no call names were extracted from the ```{REIFY_TAG} fences of {label} — the registry \
         check has nothing to verify. Either the fence tag was dropped, or the angle example \
         was rewritten without call forms."
    );
    for sentinel in ["rotate", "circular_pattern"] {
        assert!(
            names.iter().any(|n| n == sentinel),
            "no ```{REIFY_TAG} fence in {label} CALLS `{sentinel}` — the angle example no \
             longer demonstrates the dimensioned form of a gated position. Names seen: {names:?}"
        );
    }
    for name in &names {
        assert!(
            registry_family(name).is_some() || UNITS_FENCE_NAME_ALLOWLIST.contains(&name.as_str()),
            "{}",
            phantom_name_panic(
                ANGLES_CHUNK_PATH,
                &format!("the ```reify fences of its `{ANGLE_ARGS_TITLE}` section"),
                name
            )
        );
    }
}

/// Info string of the fences a section quotes compiler output in.
const QUOTED_OUTPUT_TAG: &str = "text";

/// The non-blank, trimmed lines of every ```` ```text ```` fence in `region`:
/// the diagnostics a section quotes, one per line.
fn quoted_text_lines(region: &str) -> Vec<String> {
    tagged_fence_bodies(region, QUOTED_OUTPUT_TAG, ANGLES_CHUNK_PATH)
        .join("\n")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// Every diagnostic line angles.md's angle region quotes in a ```` ```text ````
/// fence is one the compiler really emits for that region's own rejected rows.
///
/// Scrape, don't curate: the quoted text is held to the SET of messages the
/// ```` ```reify-rejected-angle ```` rows produce, never to a string written
/// here, so a rewording of the diagnostic reds the chunk's quote rather than
/// leaving it teaching wording that no longer ships. A subset check, not a
/// bijection: the chunk quotes one representative line, and the floor keeps
/// the quote from being deleted silently.
#[test]
fn quoted_angle_diagnostic_is_one_the_compiler_emits() {
    let quoted = quoted_text_lines(&angle_args_region());
    assert!(
        !quoted.is_empty(),
        "{} quotes no diagnostic in a ```{QUOTED_OUTPUT_TAG} fence — an author who hits the bare-angle \
         rejection has nothing in the chunk to recognise it by.",
        angle_args_label()
    );

    let emitted: BTreeSet<String> = angle_rejected_rows()
        .iter()
        .flat_map(|(rejected, _)| error_messages(rejected, ANGLES_CHUNK_PATH))
        .collect();
    for line in &quoted {
        assert!(
            emitted.contains(line),
            "{} quotes the diagnostic\n  {line}\nbut no row of its ```{ANGLE_REJECTED_TAG} \
             block makes the compiler emit that line. Either the wording moved or the quote was \
             edited by hand; quote a message the rows produce. Messages emitted: {emitted:#?}",
            angle_args_label()
        );
    }
}

/// The line under angles.md's torque heading that opens its region.
const TORQUE_MARKER: &str = "<!-- TORQUE-SECTION -->";

/// What [`TORQUE_MARKER`]'s region is called in a failure message.
const TORQUE_TITLE: &str = "Torque, Energy and the Angle Dimension";

/// Info string of the deliberately-invalid samples the torque region quotes
/// the compiler's verdict on: the fence gate requires every such fence to fail.
const INVALID_TAG: &str = "reify-invalid";

/// Every diagnostic line angles.md's torque region quotes is one the compiler
/// really prints for that region's own ```` ```reify-invalid ```` samples.
///
/// The torque/energy teaching hints are the diagnostics an author who writes
/// `5N*m` for a torque meets, so the chunk quotes them to be recognised. This
/// test holds the quote to what ships: each ```` ```reify-invalid ```` body is
/// compiled VERBATIM as a complete module, and every non-blank line of the
/// region's ```` ```text ```` fences must be one of the messages it produced.
/// Their wording is pinned where it is built (the param-default type-mismatch
/// tests the chunk cites); no message or hint is written here, so this test
/// only proves that what the chunk quotes is what the compiler prints.
///
/// The floor of two quoted lines is the two directions of the hint — a torque
/// written as an energy, and an energy written as a torque.
#[test]
fn torque_energy_diagnostics_quoted_in_the_chunk_are_what_the_compiler_prints() {
    let region = section_body(
        &read_chunk(ANGLES_CHUNK_PATH),
        TORQUE_MARKER,
        ANGLES_CHUNK_PATH,
        TORQUE_TITLE,
    );
    let label = format!("{ANGLES_CHUNK_PATH} § {TORQUE_TITLE}");

    let invalid = tagged_fence_bodies(&region, INVALID_TAG, ANGLES_CHUNK_PATH);
    assert!(
        !invalid.is_empty(),
        "{label} carries no ```{INVALID_TAG} fence, so the diagnostics it quotes are checked \
         against nothing. The sample that produces them must stay beside the quote."
    );

    let mut emitted: BTreeSet<String> = BTreeSet::new();
    for (ordinal, body) in invalid.iter().enumerate() {
        match compile_module(body) {
            ModuleCompile::SemanticErrors(messages) => emitted.extend(messages),
            ModuleCompile::ParseRejected(messages) => panic!(
                "{label}'s ```{INVALID_TAG} fence #{} does not even PARSE:\n{}\nIts point is \
                 the compiler's dimension check, which a parse error never reaches.\n--- fence \
                 ---\n{body}\n--- end fence ---",
                ordinal + 1,
                ModuleCompile::rendered(&messages)
            ),
            ModuleCompile::Clean => panic!(
                "{label}'s ```{INVALID_TAG} fence #{} compiles CLEAN, so the diagnostics the \
                 section quotes for it are not produced at all.\n--- fence ---\n{body}\n--- end \
                 fence ---",
                ordinal + 1
            ),
        }
    }

    let quoted = quoted_text_lines(&region);
    assert!(
        quoted.len() >= 2,
        "{label} quotes {} diagnostic line(s) in ```{QUOTED_OUTPUT_TAG} fences, expected at \
         least 2 — one for each direction of the torque/energy hint. Quoted: {quoted:?}",
        quoted.len()
    );
    for line in &quoted {
        assert!(
            emitted.contains(line),
            "{label} quotes the diagnostic\n  {line}\nbut its ```{INVALID_TAG} samples do not \
             make the compiler print that line. Either the wording moved or the quote was edited \
             by hand; quote what the compiler prints, one message per line. Messages emitted: \
             {emitted:#?}"
        );
    }
}

/// The line that opens units.md's list of named dimensions — the LAST
/// paragraph of its section, so the region holds the list and nothing else.
const NAMED_DIMENSIONS_MARKER: &str = "<!-- NAMED-DIMENSIONS -->";

/// units.md's list of named dimensions is EXACTLY `reify_core::NAMED_DIMENSIONS`
/// — every registry name listed, and nothing listed that is not one.
///
/// The list replaced a count ("35 standard named dimensions") that had rotted
/// against a registry of more, and pointed at a module that does not exist. A
/// count tells an author nothing about WHICH names exist, and any count goes
/// stale on the next added dimension; a list held to the registry in both
/// directions reds on omission (how the count rotted) and on fabrication.
/// The registry is iterated, never counted or copied here, and two names that
/// share one dimension (`Impulse` / `Momentum`) are two names to list.
#[test]
fn named_dimension_list_is_exactly_the_registry() {
    let region = section_body(
        &read_chunk(UNITS_CHUNK_PATH),
        NAMED_DIMENSIONS_MARKER,
        UNITS_CHUNK_PATH,
        "named-dimension list",
    );
    let listed: Vec<String> = unfenced_code_spans(&region)
        .unwrap_or_else(|e| panic!("{UNITS_CHUNK_PATH}'s named-dimension list: {e}"))
        .into_iter()
        .map(|span| span.text)
        .collect();
    assert!(
        !listed.is_empty(),
        "{UNITS_CHUNK_PATH}'s `{NAMED_DIMENSIONS_MARKER}` region lists no backticked name, so \
         the catalogue of named dimensions is gone or was rewritten as plain prose."
    );

    let registry: BTreeSet<&str> = NAMED_DIMENSIONS.iter().map(|(_, name)| *name).collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let duplicated: BTreeSet<&str> = listed
        .iter()
        .map(String::as_str)
        .filter(|name| !seen.insert(*name))
        .collect();
    let missing: BTreeSet<&str> = registry.difference(&seen).copied().collect();
    let extra: BTreeSet<&str> = seen.difference(&registry).copied().collect();

    assert!(
        duplicated.is_empty() && missing.is_empty() && extra.is_empty(),
        "{UNITS_CHUNK_PATH}'s named-dimension list no longer equals \
         reify_core::NAMED_DIMENSIONS.\n  missing (in the registry, not listed): {missing:?}\n  \
         extra (listed, not in the registry): {extra:?}\n  listed twice: {duplicated:?}\nList \
         every NAMED_DIMENSIONS name once, backticked. The `{NAMED_DIMENSIONS_MARKER}` region \
         must hold ONLY that list, as the last paragraph of its section, so any other \
         backticked text in it reads as an extra name."
    );
}

/// Cites units.md must carry, as the anti-vacuity floors for
/// [`cited_test_paths_in_the_units_chunk_resolve`].
///
/// The EXACT live counts, not round numbers under them — the reasoning
/// `geometry_chunk_smoke.rs::MINIMUM_FN_CITES` spells out: at a floor below the
/// live count one whole cite can be deleted while the check stays green, which
/// is precisely the regression the floor claims to catch.
///
/// Raise these WITH the chunk when a cite is added. Never lower one to go green:
/// a lowered floor is a SYNC row that has quietly stopped claiming anything. How
/// to re-measure one — and why a batched sweep under-reports — is stated once,
/// next to `geometry_chunk_smoke.rs::MINIMUM_FN_CITES`, not repeated here.
const MINIMUM_FN_CITES: usize = 25;
const MINIMUM_RS_FILES: usize = 17;
const MINIMUM_RI_FILES: usize = 3;

/// Every test units.md cites as PINNING a claim must still exist.
///
/// WHY THIS CHUNK NEEDS IT. units.md's check-visibility note marks some claims
/// PINNED and others UNPINNED, and a reader is invited to trust the distinction.
/// Without this test a PINNED row survives the deletion or rename of the test it
/// names, and the chunk — served verbatim to the in-GUI assistant — goes on
/// asserting a guarantee that no longer exists. A dangling cite is not a broken
/// link; it is a false claim.
///
/// Twin of `geometry_chunk_smoke.rs::cited_test_paths_in_the_chunk_resolve`, and
/// SHARES ITS BODY: the loop was extracted to
/// [`assert_cited_paths_resolve`] rather than copied, so a fix to the resolution
/// or existence rule lands once. See that helper for what it checks and what it
/// deliberately does not.
#[test]
fn cited_test_paths_in_the_units_chunk_resolve() {
    assert_cited_paths_resolve(
        UNITS_CHUNK_PATH,
        &read_chunk(UNITS_CHUNK_PATH),
        MINIMUM_FN_CITES,
        MINIMUM_RS_FILES,
        MINIMUM_RI_FILES,
    );
}

/// Cites angles.md must carry, as the anti-vacuity floors for
/// [`cited_test_paths_in_the_angles_chunk_resolve`]. EXACT live counts, held to
/// the same rule as [`MINIMUM_FN_CITES`]: raise them with the chunk, never lower
/// one to go green.
const MINIMUM_ANGLES_FN_CITES: usize = 18;
const MINIMUM_ANGLES_RS_FILES: usize = 6;

/// Every test angles.md cites as PINNING a claim must still exist — the twin of
/// [`cited_test_paths_in_the_units_chunk_resolve`] for the angle and torque
/// sections split out of units.md, through the same shared helper. angles.md
/// cites no `.ri` exemplar, so its `.ri` floor is zero.
#[test]
fn cited_test_paths_in_the_angles_chunk_resolve() {
    assert_cited_paths_resolve(
        ANGLES_CHUNK_PATH,
        &read_chunk(ANGLES_CHUNK_PATH),
        MINIMUM_ANGLES_FN_CITES,
        MINIMUM_ANGLES_RS_FILES,
        0,
    );
}

/// Line that opens units.md's pointer to the per-position length-argument catalogue.
const LENGTH_ARGS_XREF_MARKER: &str = "<!-- LENGTH-ARGS-XREF -->";

/// What [`LENGTH_ARGS_XREF_MARKER`]'s region is called in a failure message.
const LENGTH_ARGS_XREF_TITLE: &str = "length-argument catalogue cross-reference";

/// The topic that retrieves the chunk holding the length-argument catalogue:
/// [`GEOMETRY_CHUNK_PATH`]'s filename stem, which `fence_gate`'s check 4 holds
/// equal to the topic serving that file.
fn length_args_catalogue_topic() -> &'static str {
    Path::new(GEOMETRY_CHUNK_PATH)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_else(|| panic!("{GEOMETRY_CHUNK_PATH} must have a UTF-8 filename stem"))
}

/// units.md routes a reader to the length-argument catalogue's topic (scope: module header).
#[test]
fn units_chunk_points_at_the_geometry_length_argument_catalogue() {
    let region = section_body(
        &read_chunk(UNITS_CHUNK_PATH),
        LENGTH_ARGS_XREF_MARKER,
        UNITS_CHUNK_PATH,
        LENGTH_ARGS_XREF_TITLE,
    );

    let topic_key = format!("`{}`", length_args_catalogue_topic());
    assert!(
        region.contains(&topic_key),
        "{UNITS_CHUNK_PATH}'s `{LENGTH_ARGS_XREF_MARKER}` region never names topic {topic_key}, \
         which retrieves {GEOMETRY_CHUNK_PATH} — a pointer that names no destination points \
         nowhere. FIX: route the reader to topic {topic_key} of `reify_language_reference`."
    );
}

/// The constructors units.md names as caught only at build/eval time really are
/// INVISIBLE to the compile layer.
///
/// The complement of `documented_rejected_forms_are_actually_rejected`, and the
/// executable half of the chunk's check-visibility note. `helix` and `polygon`
/// have no `CheckableArg` LENGTH slot — `polygon` deliberately so, per
/// `builtin_signatures.rs`'s own
/// `polygon_stays_slot_free_because_its_positions_are_arity_open` — so a bare
/// number in one of them compiles CLEAN and is rejected later, which is why
/// `reify check` evaluates them to a verdict before its Severity::Error gate
/// exits 1.
///
/// `mirror` HAS MOVED BOTH WAYS. Its arity-7 pivot triple gained
/// `length_arg(1..=3, "ox"/"oy"/"oz")` slots, so this test went red exactly as its
/// panic message promised, and the row moved to the ```` ```reify-rejected ````
/// block in the commit that recorded the move — the lifecycle "WHY PIN THE
/// NEGATIVE" below describes, actually exercised. Direction-typing ι-a then
/// replaced that form with `mirror(g, point3(..), dir(..))`, whose `point3`
/// origin no slot kind describes, so the row is back here and its CLI-seam row in
/// `crates/reify-cli/tests/harness_cli_check/cli_check_bare_length_exit.rs` is
/// `Layer::Eval` again.
///
/// WHY PIN THE NEGATIVE. The chunk tells an author that `reify check` prints a
/// clean verdict beside these rejections. If a compile-layer slot is later added
/// for one of these, this test goes RED, the row moves to the
/// ```` ```reify-rejected ```` block, and its CLI-seam row in
/// cli_check_bare_length_exit.rs flips `Layer` in the same commit — so the doc
/// is corrected by the commit that closes the gap.
///
/// SCOPE — this pins the COMPILE-layer half only. That these forms are rejected
/// at eval time is pinned on the eval side by the tests the chunk cites; where
/// `reify check` stops on them is a CLI-level property this harness never
/// observes, and the chunk cites its CLI-seam pin.
#[test]
fn documented_eval_only_rejections_are_invisible_to_the_compile_layer() {
    let markdown = read_chunk(UNITS_CHUNK_PATH);
    let rows = rejected_form_rows(&markdown, EVAL_ONLY_TAG, UNITS_CHUNK_PATH);

    assert!(
        rows.len() >= MINIMUM_EVAL_ONLY_ROWS,
        "only {} eval-only row(s) scraped from {UNITS_CHUNK_PATH} — expected at least \
         {MINIMUM_EVAL_ONLY_ROWS} (`helix`, `polygon`, `mirror`). Either the \
         ```{EVAL_ONLY_TAG} block was deleted or retagged, or a row was removed while the \
         check-visibility note still names the constructor. Rows seen: {rows:?}",
        rows.len()
    );

    // NEGATIVE CONTROL. "Invisible to the compile layer" is trivially true of
    // everything if `error_messages` has stopped seeing rejections at all — a
    // broken wrapper, a helper that swallows diagnostics. Prove it still sees
    // one, using a form the OTHER block documents as compile-layer rejected.
    assert!(
        !error_messages(BARE_ZERO_FORM, UNITS_CHUNK_PATH).is_empty(),
        "negative control failed: `{BARE_ZERO_FORM}` should be REJECTED by the compile layer, \
         but this helper reports no Error diagnostics for it. Every assertion below would then \
         pass vacuously, since it only checks that a form compiles clean."
    );

    for (rejected, accepted) in &rows {
        assert_ne!(
            rejected, accepted,
            "{UNITS_CHUNK_PATH} has an eval-only row whose two columns are IDENTICAL. Both sides \
             compile clean here by construction, so such a row passes trivially while teaching \
             no migration."
        );

        let messages = error_messages(rejected, UNITS_CHUNK_PATH);
        assert!(
            messages.is_empty(),
            "{UNITS_CHUNK_PATH} lists `{rejected}` as caught only at build/eval time, but the \
             COMPILE layer now rejects it: {messages:?}. That is good news — a slot was added — \
             but the chunk is now wrong twice over: the form belongs in the ```{REJECTED_TAG} \
             block, the check-visibility note must move the constructor to the compiler-checked \
             list, and its cli_check_bare_length_exit.rs row must move to `Layer::Compiler`. \
             Move all three in the same commit."
        );

        assert_module_compiles(
            UNITS_CHUNK_PATH,
            &format!("accepted migration for `{rejected}`"),
            &wrap_form(accepted),
        );
    }
}

// --- Scanner unit tests ------------------------------------------------------
//
// `rejected_form_rows`, `strip_reify_comments`, `squash_whitespace` and
// `wrap_form` are this module's own hand-rolled text helpers, and every
// rejection assertion above is downstream of one of them.
// They are pinned DIRECTLY here rather than only through the chunk. The failure
// these guard against is self-concealing: a helper that quietly stopped
// extracting anything would leave every floor and sentinel above satisfied,
// because those are drawn from the same helpers' output.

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
/// The documented safety property of [`rejected_form_rows`] — "a scraper that
/// silently drops what it cannot parse is how a gate goes vacuous while still
/// looking like it is doing work" — asserted directly. Without this control that
/// property is only prose: a `continue` in place of the `panic!` would make a
/// malformed row invisible, and every floor above would still be satisfied by
/// the well-formed rows around it.
#[test]
#[should_panic(expected = "has a row this scan cannot read")]
fn rejected_form_rows_panics_on_a_row_missing_its_separator() {
    let markdown = format!("```{REJECTED_TAG}\nbox(0, 0, 0)\n```\n");
    let _ = rejected_form_rows(&markdown, REJECTED_TAG, UNITS_CHUNK_PATH);
}

/// A well-formed synthetic block scrapes to trimmed `(rejected, accepted)`
/// pairs, and `//` annotations are not mistaken for rows.
///
/// The POSITIVE half of the control above: `#[should_panic]` alone would still
/// pass if the scraper panicked on everything.
#[test]
fn rejected_form_rows_pairs_the_two_columns_and_ignores_annotations() {
    let markdown = format!(
        "```{REJECTED_TAG}\n// an annotation, not a row\nbox(0, 0, 0)  {ROW_SEPARATOR}  box(0mm, 0mm, 0mm)\n```\n"
    );
    assert_eq!(
        rejected_form_rows(&markdown, REJECTED_TAG, UNITS_CHUNK_PATH),
        vec![("box(0, 0, 0)".to_string(), "box(0mm, 0mm, 0mm)".to_string())]
    );
}

/// `squash_whitespace` equates the spellings a doc author may legitimately
/// choose, and still distinguishes different forms.
///
/// The second assertion is what stops the fix for the over-strict comparison
/// from over-correcting into a check that passes on any row at all.
#[test]
fn squash_whitespace_equates_respacings_but_not_different_forms() {
    for spelling in ["box(0,0,0)", "box( 0, 0, 0 )", "box(0,\n0,\t0)"] {
        assert_eq!(
            squash_whitespace(spelling),
            squash_whitespace(BARE_ZERO_FORM),
            "`{spelling}` is the same row as `{BARE_ZERO_FORM}`, respaced"
        );
    }
    assert_ne!(
        squash_whitespace("box(0mm, 0mm, 0mm)"),
        squash_whitespace(BARE_ZERO_FORM)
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
        UNITS_CHUNK_PATH,
        "wrap_form unit test: a dimensioned form referencing `g`",
        &wrap_form("mirror(g, point3(0mm, 0mm, 0mm), dir(1, 0, 0))"),
    );
}
