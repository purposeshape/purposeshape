//! Compile-smoke + registry test for the "units" language-reference chunk
//! (`crates/reify-mcp/src/tools/chunks/units.md`), served to the in-GUI
//! assistant via `reify_language_reference`.
//!
//! Reads units.md through the binary's shared scanners rather than scanners of
//! its own: sections through `chunk_markdown.rs`'s `section_body`, row blocks
//! through `rejected_forms.rs`'s `rejected_form_rows`, cites
//! through `chunk_cite_gate.rs`'s `assert_cited_paths_resolve`, the call names
//! of its ```` ```reify ```` fences through `doc_forms.rs`'s AST walk
//! (`fence_call_forms` / `callee_names`), and their registry through
//! `callable_registries.rs`. What "compiles clean" means is
//! `module_compile.rs`'s; `fence_call_forms` holds every ```` ```reify ```` fence
//! of the "Dimensioned Geometry Arguments" section to a shape stricter than
//! that — see its doc. The chunk's construction-boundary fences are
//! `construction_boundary_chunk_smoke.rs`'s.
//!
//! The `rejected --> accepted` row machinery — scraping a row block, wrapping a
//! form in a module, and the per-slot rejection assertion (`SlotRejection`) —
//! is `rejected_forms.rs`'s, and its scanner unit tests live there; this file
//! owns no helper of that kind.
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
//! It also pins the eval-only block (forms no compile-layer slot sees), the
//! named-dimension list against `reify_core::NAMED_DIMENSIONS`, the `@display`
//! diagnostic the round-trip section quotes against what its
//! ```` ```reify-invalid ```` sample makes the compiler print (through
//! `quoted_diagnostics.rs`), the chunk's cite floors, and the topics its two
//! pointers name: `<!-- LENGTH-ARGS-XREF -->` the geometry chunk's,
//! `<!-- ANGLES-XREF -->` the angles chunk's.
//!
//! The angle and torque sections live in angles.md; their checks are
//! `angles_chunk_smoke.rs`.
//!
//! # What is NOT established
//!
//! THE CANONICAL SCOPE STATEMENT FOR THIS FILE — test docstrings point back here.
//!
//! - **No prose is pinned.** Nothing here matches a sentence, a heading, or an
//!   ordering. The only structural pins are the byte-exact fence info strings
//!   (```` ```reify ```` / ```` ```reify-rejected ```` /
//!   ```` ```reify-rejected-at-eval ```` / ```` ```reify-invalid ```` /
//!   ```` ```text ````), the one-cite-per-line format, the inert HTML-comment
//!   markers that open the named-dimension list (`<!-- NAMED-DIMENSIONS -->`)
//!   and the round-trip section (`<!-- ROUND-TRIP-SECTION -->`), and the
//!   `<!-- LENGTH-ARGS-XREF -->` and `<!-- ANGLES-XREF -->` markers with the
//!   backticked topic each region must name, all of which are house convention
//!   precisely so the surrounding wording stays free to change.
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

use reify_core::NAMED_DIMENSIONS;
use reify_core::units::LENGTH_MIGRATION_HINT;
use reify_test_support::LENGTH_SLOT_DIAGNOSTIC_MARKER;

use crate::callable_registries::{phantom_name_panic, registry_family};
use crate::chunk_cite_gate::assert_cited_paths_resolve;
use crate::chunk_io::{
    ANGLES_CHUNK_PATH, GEOMETRY_CHUNK_PATH, UNITS_CHUNK_PATH, assert_region_names_topic, read_chunk,
};
use crate::chunk_markdown::section_body;
use crate::doc_forms::{callee_names, fence_call_forms, unfenced_code_spans};
use crate::quoted_diagnostics::assert_invalid_samples_print_what_is_quoted;
use crate::rejected_forms::{
    SlotRejection, assert_module_compiles, assert_rejected_as_documented, error_messages,
    rejected_form_rows, squash_whitespace, wrap_form,
};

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

/// The LENGTH slot: the ```` ```reify-rejected ```` block's contract.
const LENGTH_SLOT: SlotRejection = SlotRejection {
    marker: LENGTH_SLOT_DIAGNOSTIC_MARKER,
    hint: LENGTH_MIGRATION_HINT,
};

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

/// The distinct callee names of the ```` ```reify ```` fences in
/// [`GEOMETRY_ARGS_SECTION`], read through [`section_body`].
fn geometry_args_fence_callee_names() -> Vec<String> {
    let section = section_body(
        &read_chunk(UNITS_CHUNK_PATH),
        GEOMETRY_ARGS_SECTION,
        UNITS_CHUNK_PATH,
        geometry_args_title(),
    );
    callee_names(&fence_call_forms(&section, &geometry_args_label()))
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
        assert_rejected_as_documented(rejected, UNITS_CHUNK_PATH, &LENGTH_SLOT);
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

    assert_rejected_as_documented(BARE_ZERO_FORM, UNITS_CHUNK_PATH, &LENGTH_SLOT);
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

/// The line under units.md's round-trip heading that opens its region, so the
/// heading's wording stays free to change.
const ROUND_TRIP_MARKER: &str = "<!-- ROUND-TRIP-SECTION -->";

/// What [`ROUND_TRIP_MARKER`]'s region is called in a failure message.
const ROUND_TRIP_TITLE: &str = "What Reify Prints, Reify Reads";

/// The floor on the round-trip region's quoted lines: the one `@display`
/// diagnostic a label spelled with a superscript meets.
const MINIMUM_QUOTED_DISPLAY_LINES: usize = 1;

/// Every diagnostic line units.md's round-trip region quotes is one the
/// compiler really prints for that region's own ```` ```reify-invalid ````
/// sample.
///
/// The region quotes the `@display` error an author meets after the curated
/// labels became ASCII, so they recognise it. The fence gate only requires the
/// sample to fail for SOME reason, so a regression that made it fail
/// differently would leave the chunk quoting a message that no longer ships;
/// this test holds the quote to what the sample makes the compiler print,
/// through [`assert_invalid_samples_print_what_is_quoted`], the same steps the
/// angles chunk's torque quote is held to. No message is written here; the
/// wording is pinned where it is built, by the `annotations/display.rs` tests
/// the chunk cites.
#[test]
fn display_label_diagnostic_quoted_in_the_chunk_is_what_the_compiler_prints() {
    let region = section_body(
        &read_chunk(UNITS_CHUNK_PATH),
        ROUND_TRIP_MARKER,
        UNITS_CHUNK_PATH,
        ROUND_TRIP_TITLE,
    );
    assert_invalid_samples_print_what_is_quoted(
        &region,
        UNITS_CHUNK_PATH,
        &format!("{UNITS_CHUNK_PATH} § {ROUND_TRIP_TITLE}"),
        MINIMUM_QUOTED_DISPLAY_LINES,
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
const MINIMUM_FN_CITES: usize = 26;
const MINIMUM_RS_FILES: usize = 17;
const MINIMUM_RI_FILES: usize = 4;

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

/// Line that opens units.md's pointer to the per-position length-argument catalogue.
const LENGTH_ARGS_XREF_MARKER: &str = "<!-- LENGTH-ARGS-XREF -->";

/// What [`LENGTH_ARGS_XREF_MARKER`]'s region is called in a failure message.
const LENGTH_ARGS_XREF_TITLE: &str = "length-argument catalogue cross-reference";

/// Line that opens units.md's pointer to the chunk the angle and torque
/// sections were split into.
const ANGLES_XREF_MARKER: &str = "<!-- ANGLES-XREF -->";

/// What [`ANGLES_XREF_MARKER`]'s region is called in a failure message.
const ANGLES_XREF_TITLE: &str = "Angles and Torque cross-reference";

/// Assert units.md's region opened by `marker` names the topic that retrieves
/// the chunk at `destination`.
fn assert_units_xref_names_topic(marker: &str, title: &str, destination: &'static str) {
    let region = section_body(
        &read_chunk(UNITS_CHUNK_PATH),
        marker,
        UNITS_CHUNK_PATH,
        title,
    );
    assert_region_names_topic(
        &region,
        &format!("{UNITS_CHUNK_PATH}'s `{marker}` region"),
        destination,
    );
}

/// units.md routes a reader to the length-argument catalogue's topic (scope: module header).
#[test]
fn units_chunk_points_at_the_geometry_length_argument_catalogue() {
    assert_units_xref_names_topic(
        LENGTH_ARGS_XREF_MARKER,
        LENGTH_ARGS_XREF_TITLE,
        GEOMETRY_CHUNK_PATH,
    );
}

/// units.md routes a reader to the topic holding the angle rule and the torque
/// spelling, which were split out of it (scope: module header). A rename or
/// merge of that topic moves [`ANGLES_CHUNK_PATH`], so the pointer reds here
/// instead of sending the reader to a topic that no longer exists.
#[test]
fn units_chunk_points_at_the_angles_chunk() {
    assert_units_xref_names_topic(ANGLES_XREF_MARKER, ANGLES_XREF_TITLE, ANGLES_CHUNK_PATH);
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
