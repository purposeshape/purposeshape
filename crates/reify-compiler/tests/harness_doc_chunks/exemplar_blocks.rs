//! How a best-practices exemplar's commented ANTI-PATTERN block is read.
//!
//! An exemplar under `examples/best_practices/` states the form it replaces in
//! a comment, not a fence: a `//` line carrying [`ANTI_PATTERN_MARKER`], then a
//! run of lines each opened by [`BLOCK_LINE_PREFIX`]. [`anti_pattern_block`]
//! uncomments that run so a gate can hand it to the compiler, and
//! [`read_exemplar`] reads the exemplar at runtime. What the block holds (a
//! whole module, or `rejected --> accepted` rows) is the calling gate's
//! business, not this module's.

use crate::chunk_io::repo_root;

/// The text a `//` comment line carries to open an exemplar's anti-pattern
/// block.
pub(crate) const ANTI_PATTERN_MARKER: &str = "ANTI-PATTERN";

/// What opens every line of the commented block: `//`, one space, then the
/// 4-space code indent the corpus uses for code inside a comment.
pub(crate) const BLOCK_LINE_PREFIX: &str = "//     ";

/// The block commented out after the first `//` line carrying
/// [`ANTI_PATTERN_MARKER`]: the maximal run of consecutive
/// [`BLOCK_LINE_PREFIX`] lines that starts at the first such line after the
/// marker, each with the prefix stripped.
///
/// Panics, naming `exemplar_path`, when `source` has no marker or no run
/// follows it.
pub(crate) fn anti_pattern_block(source: &str, exemplar_path: &str) -> String {
    let mut lines = source.lines();
    lines
        .by_ref()
        .find(|line| line.trim_start().starts_with("//") && line.contains(ANTI_PATTERN_MARKER))
        .unwrap_or_else(|| {
            panic!(
                "{exemplar_path}: no `//` line carries the {ANTI_PATTERN_MARKER:?} marker \
                 that opens the commented anti-pattern block"
            )
        });
    let block: String = lines
        .skip_while(|line| !line.starts_with(BLOCK_LINE_PREFIX))
        .take_while(|line| line.starts_with(BLOCK_LINE_PREFIX))
        .map(|line| format!("{}\n", &line[BLOCK_LINE_PREFIX.len()..]))
        .collect();
    assert!(
        !block.is_empty(),
        "{exemplar_path}: no {BLOCK_LINE_PREFIX:?} line follows the {ANTI_PATTERN_MARKER:?} \
         marker, so there is no commented anti-pattern block to read"
    );
    block
}

/// The text of the exemplar at the repo-relative `path`, read at runtime so
/// that a missing exemplar fails the one test reading it, naming the path,
/// rather than the build of the whole binary.
pub(crate) fn read_exemplar(path: &str) -> String {
    std::fs::read_to_string(repo_root().join(path))
        .unwrap_or_else(|e| panic!("{path} must be readable ({e})"))
}

// ---------------------------------------------------------------------------
// Hermetic controls — synthetic sources only.
// ---------------------------------------------------------------------------

/// What the synthetic sources below are called in a panic, in place of a path.
const SYNTHETIC_PATH: &str = "exemplar_blocks.rs synthetic source";

#[test]
fn anti_pattern_block_uncomments_the_run_after_the_marker() {
    let source = "module control\n\
                  //     let before_the_marker = 1\n\
                  // ANTI-PATTERN this replaces:\n\
                  //\n\
                  //     structure def Plate {\n\
                  //         param width : Length = 50 // ParamDefaultTypeMismatch\n\
                  //     }\n\
                  // a plain comment line ends the run\n\
                  //     let after_the_run = 2\n";
    assert_eq!(
        anti_pattern_block(source, SYNTHETIC_PATH),
        "structure def Plate {\n    param width : Length = 50 // ParamDefaultTypeMismatch\n}\n",
        "only the prefixed run after the marker is the block, its prefix stripped"
    );
}

#[test]
#[should_panic(expected = "marker that opens")]
fn anti_pattern_block_refuses_a_source_with_no_marker() {
    anti_pattern_block(
        "module control\n//     let x : Length = 5mm\n",
        SYNTHETIC_PATH,
    );
}

#[test]
#[should_panic(expected = "no commented anti-pattern block")]
fn anti_pattern_block_refuses_a_marker_with_no_run_after_it() {
    anti_pattern_block(
        "//     let before_the_marker = 1\n// ANTI-PATTERN\n// plain comment\n",
        SYNTHETIC_PATH,
    );
}
