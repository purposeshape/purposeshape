//! Holds the compiler output a chunk region quotes to what the compiler really
//! prints: every line of the region's ```` ```text ```` fences must be a
//! message its own deliberately-invalid samples produce. Scrape, don't curate:
//! no message is written here, so a reworded diagnostic reds the chunk's quote
//! instead of leaving it teaching wording that no longer ships.

use std::collections::BTreeSet;

use crate::chunk_markdown::tagged_fence_bodies;
use crate::module_compile::{ModuleCompile, compile_module};

/// Info string of the fences a section quotes compiler output in.
pub(crate) const QUOTED_OUTPUT_TAG: &str = "text";

/// Info string of the deliberately-invalid samples a section quotes the
/// compiler's verdict on: the fence gate requires every such fence to fail.
const INVALID_TAG: &str = "reify-invalid";

/// The non-blank, trimmed lines of every ```` ```text ```` fence in `region`, a
/// region of the chunk at `chunk`: the diagnostics that region quotes, one per
/// line.
pub(crate) fn quoted_text_lines(region: &str, chunk: &str) -> Vec<String> {
    tagged_fence_bodies(region, QUOTED_OUTPUT_TAG, chunk)
        .join("\n")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// Assert every diagnostic line `region` quotes in a ```` ```text ```` fence is
/// one the compiler prints for that region's own ```` ```reify-invalid ````
/// samples, and that it quotes at least `minimum_quoted` such lines.
///
/// Each ```` ```reify-invalid ```` body is compiled VERBATIM as a complete
/// module and must PARSE and then fail with compile-layer Errors: a sample that
/// compiles clean produces nothing to quote, and one that does not parse never
/// reaches the check the section is about. A subset check, not a bijection: a
/// region may quote one representative line of several. `label` names the
/// region in a failure message; `chunk` is the chunk it belongs to.
pub(crate) fn assert_invalid_samples_print_what_is_quoted(
    region: &str,
    chunk: &str,
    label: &str,
    minimum_quoted: usize,
) {
    let invalid = tagged_fence_bodies(region, INVALID_TAG, chunk);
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
                 a compile-layer check, which a parse error never reaches.\n--- fence \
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

    let quoted = quoted_text_lines(region, chunk);
    assert!(
        quoted.len() >= minimum_quoted,
        "{label} quotes {} diagnostic line(s) in ```{QUOTED_OUTPUT_TAG} fences, expected at \
         least {minimum_quoted}. Quoted: {quoted:?}",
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

// --- Negative control --------------------------------------------------------

/// A quoted line the sample does not make the compiler print is RED.
///
/// The property every caller relies on, asserted directly: a membership check
/// that had gone permissive (a `contains` turned the wrong way round, an
/// `emitted` set filled from the quote itself) would leave each chunk's quote
/// unchecked while its test stayed green. The sample is a real compile-layer
/// rejection, so the panic comes from the quote comparison rather than from
/// the sample checks above it.
#[test]
#[should_panic(expected = "do not make the compiler print that line")]
fn a_quoted_line_the_sample_does_not_print_is_rejected() {
    let region = format!(
        "```{INVALID_TAG}\nstructure def S {{\n    param w : Length = 5\n}}\n```\n\n\
         ```{QUOTED_OUTPUT_TAG}\nno compiler ever prints this line\n```\n"
    );
    assert_invalid_samples_print_what_is_quoted(
        &region,
        "quoted_diagnostics.rs synthetic input",
        "a synthetic region",
        1,
    );
}
