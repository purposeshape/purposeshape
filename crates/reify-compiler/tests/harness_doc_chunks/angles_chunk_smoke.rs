//! Truth checks for the "angles" language-reference chunk
//! (`crates/reify-mcp/src/tools/chunks/angles.md`), served to the in-GUI
//! assistant via `reify_language_reference`.
//!
//! The chunk teaches the angle rule (a bare number at an angle position is
//! rejected) and how to spell a torque. Task 5790 wrote both sections into
//! units.md; they were split into their own topic to keep units.md under the
//! per-topic retrieval ceiling, and this file followed them. Each check feeds
//! CHUNK-DERIVED BYTES to the real compiler or to a live name registry, through
//! the binary's shared scanners: rows through `rejected_forms.rs`, fences
//! through `chunk_markdown.rs`, call names through `doc_forms.rs`, quoted
//! diagnostics through `quoted_diagnostics.rs`, and cites through
//! `chunk_cite_gate.rs`.
//!
//! # What this file guards
//!
//! 1. Every row of the ```` ```reify-rejected-angle ```` block is rejected at
//!    an ANGLE slot, naming its argument and carrying the angle migration hint,
//!    its dimensioned migration compiles clean, and the block has a row for
//!    every call in [`ANGLE_GATED_CALLEES`]
//!    (`documented_bare_angle_forms_are_actually_rejected`).
//! 2. Every call name in the angle section's ```` ```reify ```` fences is a
//!    real registry entry (`angle_section_fences_call_only_registry_names`).
//! 3. Every diagnostic line the angle section quotes is one the compiler emits
//!    for that section's rejected rows
//!    (`quoted_angle_diagnostic_is_one_the_compiler_emits`).
//! 4. Every diagnostic line the torque section quotes is one the compiler
//!    prints for that section's ```` ```reify-invalid ```` sample
//!    (`torque_energy_diagnostics_quoted_in_the_chunk_are_what_the_compiler_prints`).
//! 5. Every test the chunk cites resolves
//!    (`cited_test_paths_in_the_angles_chunk_resolve`).
//! 6. Every `bare --> dimensioned` row of the best-practices exemplar's
//!    commented anti-pattern block ([`ANGLES_EXEMPLAR_PATH`]) meets property
//!    1's contract, and the block has a row for every call in
//!    [`EXEMPLAR_GATED_CALLEES`]
//!    (`exemplar_bare_angle_rows_are_rejected_and_their_migrations_compile`).
//!
//! The fence gate compiles the chunk's ```` ```reify ```` fences and requires
//! its ```` ```reify-invalid ```` fence to fail; this file does not repeat that.
//!
//! # What is NOT established
//!
//! THE CANONICAL SCOPE STATEMENT FOR THIS FILE — test docstrings point back here.
//!
//! - **No prose is pinned.** Nothing here matches a sentence, a heading, or an
//!   ordering. The only structural pins are the byte-exact fence info strings
//!   (```` ```reify ```` / ```` ```reify-rejected-angle ```` /
//!   ```` ```reify-invalid ```` / ```` ```text ````), the one-cite-per-line
//!   format, and the two HTML-comment markers that open a region
//!   (`<!-- ANGLE-ARGS-SECTION -->`, `<!-- TORQUE-SECTION -->`), so the
//!   surrounding wording stays free to change. A quoted ```` ```text ```` line
//!   is compared to what the compiler emits, never to a string written here.
//! - **Compile acceptance is not a signature check.** A `structure def` body
//!   types an unresolved call from its FIRST argument's `result_type`, so an
//!   unknown call NAME is not itself an error. That is why registry membership
//!   (property 2) is a separate assertion rather than part of a fence compile.
//! - **Where `reify check` stops on these forms is NOT observed here.** It is a
//!   CLI-level property; this harness compiles in-process and never runs the
//!   binary.

use std::collections::BTreeSet;

use reify_core::units::ANGLE_MIGRATION_HINT;
use reify_test_support::ANGLE_SLOT_DIAGNOSTIC_MARKER;

use crate::callable_registries::{phantom_name_panic, registry_family};
use crate::chunk_cite_gate::assert_cited_paths_resolve;
use crate::chunk_io::{ANGLES_CHUNK_PATH, read_chunk};
use crate::chunk_markdown::section_body;
use crate::doc_forms::{callee_names, fence_call_forms, span_callee};
use crate::exemplar_blocks::{BLOCK_LINE_PREFIX, anti_pattern_block, read_exemplar};
use crate::quoted_diagnostics::{
    QUOTED_OUTPUT_TAG, assert_invalid_samples_print_what_is_quoted, quoted_text_lines,
};
use crate::rejected_forms::{
    SlotRejection, assert_module_compiles, assert_rejected_as_documented, error_messages,
    form_rows, rejected_form_rows, wrap_form,
};

/// The ANGLE slot: the ```` ```reify-rejected-angle ```` block's contract.
const ANGLE_SLOT: SlotRejection = SlotRejection {
    marker: ANGLE_SLOT_DIAGNOSTIC_MARKER,
    hint: ANGLE_MIGRATION_HINT,
};

/// Info string of the ANGLE rejected-forms block. A tag of its own, not rows of
/// a ```` ```reify-rejected ```` block: [`rejected_form_rows`] selects by
/// byte-exact tag across the WHOLE chunk, so an angle row in a LENGTH block
/// would be held to the LENGTH slot's marker and hint and fail for the wrong
/// reason. Any tag other than a bare `reify` is exempt from the fence gate's
/// zero-Error compile, which a block of deliberately rejected forms needs.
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

/// The distinct callee names of the ```` ```reify ```` fences in angles.md's
/// angle-argument region.
fn angle_args_fence_callee_names() -> Vec<String> {
    callee_names(&fence_call_forms(&angle_args_region(), &angle_args_label()))
}

/// Minimum rows the ```` ```reify-rejected-angle ```` block must carry.
///
/// The EXACT set the chunk is required to document, one row per entry of
/// [`ANGLE_GATED_CALLEES`]: `rotate`, `rotate_around`, `revolve`, `arc` (both
/// angles and the bare `0`), the 4-arg `draft`, `circular_pattern` (whose bare
/// number was once read as degrees), the two directional-selector arms
/// (`faces_by_normal`, `edges_parallel_to`) and the edge-class arm
/// (`top_edges`). At a lower floor one row could be deleted while this still
/// passed. Raise it with the block; never lower it to go green.
/// [`ANGLE_GATED_CALLEES`] pins WHICH calls.
const MINIMUM_REJECTED_ANGLE_ROWS: usize = 9;

/// Every call whose angle position angles.md documents as rejecting a bare
/// number must open some row of the ```` ```reify-rejected-angle ```` block,
/// so the rule's position list is executable rather than prose.
///
/// The selectors are sampled one per `angle_arg` ARM of
/// `builtin_signatures.rs`, never one per family, because the directional
/// family spans two arms: `faces_by_normal` has an arm of its own (its
/// direction slot is `dir`), and `edges_parallel_to` stands for the arm it
/// shares with `faces_perpendicular_to` and `edges_perpendicular_to` (slot
/// `axis`). `top_edges` stands for the one arm all five edge-class selectors
/// share. A selector added to a shared arm is covered by that arm's row; a new
/// arm needs a row and an entry here.
const ANGLE_GATED_CALLEES: &[&str] = &[
    "rotate",
    "rotate_around",
    "revolve",
    "arc",
    "draft",
    "circular_pattern",
    "faces_by_normal",
    "edges_parallel_to",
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
/// The angle twin of units_chunk_smoke.rs's
/// `documented_rejected_forms_are_actually_rejected`, through the same
/// `rejected_forms.rs` helpers: the rejected column must produce an Error that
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
    assert_rows_hold_the_angle_rule(
        &angle_rejected_rows(),
        &format!("{ANGLES_CHUNK_PATH}'s ```{ANGLE_REJECTED_TAG} block"),
        "the fence was deleted or retagged (its info string is matched BYTE-EXACTLY)",
        MINIMUM_REJECTED_ANGLE_ROWS,
        ANGLE_GATED_CALLEES,
    );
}

/// Holds `rows`, scraped from `source`, to the ANGLE slot's contract: at least
/// `min_rows` rows; per row, two different columns, a rejected column that
/// [`assert_rejected_as_documented`] accepts at [`ANGLE_SLOT`], and an accepted
/// column that compiles clean; and a row opening with every call in
/// `required_callees`. The one statement of that contract, shared by the
/// chunk's block and the exemplar's.
///
/// `how_lost` is the caller's own account of how its block can drop out of the
/// scrape, which differs by source: a chunk's fence goes missing one way, an
/// exemplar's commented block another. The floor's panic quotes it.
fn assert_rows_hold_the_angle_rule(
    rows: &[(String, String)],
    source: &str,
    how_lost: &str,
    min_rows: usize,
    required_callees: &[&str],
) {
    assert!(
        rows.len() >= min_rows,
        "only {} bare-angle row(s) scraped from {source} — expected at least {min_rows}. \
         Either {how_lost}, or a row was removed while the angle rule still names its \
         position. Rows seen: {rows:?}",
        rows.len()
    );

    // The POSITIVE control, through the same helper: a wrapper that produced
    // garbage would make every row "reject" for a reason unrelated to angles.
    assert_module_compiles(
        source,
        "positive control for the bare-angle scan",
        &wrap_form("rotate(g, dir(0, 0, 1), 45deg)"),
    );

    for (rejected, accepted) in rows {
        assert_ne!(
            rejected, accepted,
            "{source} has a bare-angle row whose two columns are IDENTICAL, so it teaches no \
             migration and would pass any assertion trivially"
        );
        assert_rejected_as_documented(rejected, source, &ANGLE_SLOT);
        assert_module_compiles(
            source,
            &format!("accepted migration for `{rejected}`"),
            &wrap_form(accepted),
        );
    }

    let row_callees: BTreeSet<&str> = rows
        .iter()
        .filter_map(|(rejected, _)| span_callee(rejected))
        .collect();
    for callee in required_callees {
        assert!(
            row_callees.contains(callee),
            "{source} has no row calling `{callee}(…)`, so the angle position the rule names \
             for `{callee}` has no executable rejection behind it. Add the bare form `-->` its \
             dimensioned twin. Row callees seen: {row_callees:?}"
        );
    }
}

/// The best-practices exemplar for rotating by an angle and rating a torque,
/// whose commented anti-pattern block is a run of `bare --> dimensioned` rows.
const ANGLES_EXEMPLAR_PATH: &str = "examples/best_practices/angles_and_torque.ri";

/// The floor on the exemplar's rows: one per [`EXEMPLAR_GATED_CALLEES`] entry,
/// derived from that list so a callee added there raises the floor with it.
const MINIMUM_EXEMPLAR_ANGLE_ROWS: usize = EXEMPLAR_GATED_CALLEES.len();

/// The calls the exemplar's anti-pattern rows must keep showing a bare angle at.
const EXEMPLAR_GATED_CALLEES: &[&str] = &["rotate", "revolve", "circular_pattern"];

/// Every `bare --> dimensioned` row of the exemplar's commented anti-pattern
/// block is held to the same ANGLE-slot contract as angles.md's
/// ```` ```reify-rejected-angle ```` block: the bare form is rejected naming its
/// argument and carrying the angle migration hint, and its migration compiles
/// clean. So the exemplar's anti-pattern is executable rather than prose.
///
/// SCOPE — see "What is NOT established" in the module doc.
#[test]
fn exemplar_bare_angle_rows_are_rejected_and_their_migrations_compile() {
    let block = anti_pattern_block(&read_exemplar(ANGLES_EXEMPLAR_PATH), ANGLES_EXEMPLAR_PATH);
    let label = format!("{ANGLES_EXEMPLAR_PATH}'s commented anti-pattern block");
    assert_rows_hold_the_angle_rule(
        &form_rows(&block, &label),
        &label,
        &format!(
            "a row lost its {BLOCK_LINE_PREFIX:?} prefix (re-indented), or a plain `//` line \
             now splits the run, which ends at the first line without that prefix"
        ),
        MINIMUM_EXEMPLAR_ANGLE_ROWS,
        EXEMPLAR_GATED_CALLEES,
    );
}

/// Names angles.md's angle-section fences may call that are in none of the
/// reachable registries, each with its justification.
///
/// `dir`, `axis_z` and `plane_xy` are `DATUM_CONSTRUCTOR_NAMES` entries, which
/// `CALLABLE_NAME_REGISTRIES` reaches, so none of them belongs here. An entry
/// here is a CLAIM that a name is real-but-unreachable, so write why next to it.
const ANGLES_FENCE_NAME_ALLOWLIST: &[&str] = &[
    // The origin of `rotate_around`, `revolve`, `arc` and `axis_z`:
    // `math_signatures::MATH_CONSTRUCTION_NAMES`, a private module.
    "point3",
];

/// Every call name in the ```` ```reify ```` fences of angles.md's angle region
/// must be a REAL registry entry — the phantom-name direction, applied to the
/// section an author copies when a bare angle was just rejected. The fence gate
/// compiles these fences, but a `structure def` body types an unknown call from
/// its first argument, so the compile alone cannot catch a phantom name.
///
/// SCOPE — NAMES only; see "What is NOT established" in the module doc.
#[test]
fn angle_section_fences_call_only_registry_names() {
    let label = angle_args_label();
    let names = angle_args_fence_callee_names();

    assert!(
        !names.is_empty(),
        "no call names were extracted from the ```reify fences of {label} — the registry \
         check has nothing to verify. Either the fence tag was dropped, or the angle example \
         was rewritten without call forms."
    );
    for sentinel in ["rotate", "circular_pattern"] {
        assert!(
            names.iter().any(|n| n == sentinel),
            "no ```reify fence in {label} CALLS `{sentinel}` — the angle example no longer \
             demonstrates the dimensioned form of a gated position. Names seen: {names:?}"
        );
    }
    for name in &names {
        assert!(
            registry_family(name).is_some() || ANGLES_FENCE_NAME_ALLOWLIST.contains(&name.as_str()),
            "{}",
            phantom_name_panic(
                ANGLES_CHUNK_PATH,
                &format!("the ```reify fences of its `{ANGLE_ARGS_TITLE}` section"),
                name
            )
        );
    }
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
    let quoted = quoted_text_lines(&angle_args_region(), ANGLES_CHUNK_PATH);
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

/// The floor on the torque region's quoted lines: the two directions of the
/// hint, a torque written as an energy and an energy written as a torque.
const MINIMUM_QUOTED_TORQUE_LINES: usize = 2;

/// Every diagnostic line angles.md's torque region quotes is one the compiler
/// really prints for that region's own ```` ```reify-invalid ```` samples.
///
/// The torque/energy teaching hints are the diagnostics an author who writes
/// `5N*m` for a torque meets, so the chunk quotes them to be recognised. This
/// test holds the quote to what ships, through
/// [`assert_invalid_samples_print_what_is_quoted`]: each sample is compiled
/// VERBATIM, and every quoted line must be one of the messages it produced.
/// Their wording is pinned where it is built (the param-default type-mismatch
/// tests the chunk cites); no message or hint is written here, so this test
/// only proves that what the chunk quotes is what the compiler prints.
#[test]
fn torque_energy_diagnostics_quoted_in_the_chunk_are_what_the_compiler_prints() {
    let region = section_body(
        &read_chunk(ANGLES_CHUNK_PATH),
        TORQUE_MARKER,
        ANGLES_CHUNK_PATH,
        TORQUE_TITLE,
    );
    assert_invalid_samples_print_what_is_quoted(
        &region,
        ANGLES_CHUNK_PATH,
        &format!("{ANGLES_CHUNK_PATH} § {TORQUE_TITLE}"),
        MINIMUM_QUOTED_TORQUE_LINES,
    );
}

/// Cite floors for [`cited_test_paths_in_the_angles_chunk_resolve`]:
/// `<path>::<fn>` cites, distinct `.rs` files, then distinct `.ri` files (the
/// one exemplar, [`ANGLES_EXEMPLAR_PATH`], which both sections name). The
/// EXACT live counts, never round numbers under them — why exact, and how to
/// re-measure one, is stated once next to `geometry_chunk_smoke.rs`'s
/// `MINIMUM_FN_CITES`. Raise them WITH the chunk; never lower one to go green.
const MINIMUM_FN_CITES: usize = 18;
const MINIMUM_RS_FILES: usize = 6;
const MINIMUM_RI_FILES: usize = 1;

/// Every test angles.md cites as PINNING a claim must still exist.
///
/// The chunk's SYNC notes mark each claim PINNED or UNPINNED, and a reader is
/// invited to trust the distinction. A renamed or deleted test would silently
/// turn a PINNED row into a false claim — worse than plain prose, because the
/// row still LOOKS load-bearing.
///
/// The mechanism is shared with every other chunk module that floors its cites;
/// see [`assert_cited_paths_resolve`] for what it checks and what it does NOT
/// (an existence check, never a semantic one).
#[test]
fn cited_test_paths_in_the_angles_chunk_resolve() {
    assert_cited_paths_resolve(
        ANGLES_CHUNK_PATH,
        &read_chunk(ANGLES_CHUNK_PATH),
        MINIMUM_FN_CITES,
        MINIMUM_RS_FILES,
        MINIMUM_RI_FILES,
    );
}
