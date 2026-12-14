//! The child-boundary predicate the partition boundary tests share: which lines
//! of a child module reach its parent outside a `#[cfg(test)]` item.

use reify_audit::source_shape::{
    BraceMode, CodeView, CommentSyntax, TEST_ONLY_STRICT, test_line_mask,
};
use std::path::{Path, PathBuf};

/// Every `.rs` file under `dir`, at any depth, sorted.
pub fn rust_files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let entries = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
        for entry in entries {
            let path = entry
                .unwrap_or_else(|e| panic!("cannot read an entry of {}: {e}", dir.display()))
                .path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Each 1-based line of the Rust `source` of a child of module `parent` that
/// reaches the parent outside a `#[cfg(test)]` item, with the line's text: a
/// `crate::<parent>` path, or a `super::` not immediately followed by
/// `<sibling>::` for one of the child's `lower_siblings`. With no lower
/// siblings, every `super::` is a reach.
pub fn parent_reaches_outside_tests<'a>(
    source: &'a str,
    parent: &str,
    lower_siblings: &[&str],
) -> Vec<(usize, &'a str)> {
    let absolute_parent = format!("crate::{parent}");
    let view = CodeView::new(source, CommentSyntax::Slash);
    let in_test = test_line_mask(&view, TEST_ONLY_STRICT, BraceMode::LiteralAware);
    source
        .lines()
        .zip(in_test)
        .enumerate()
        .filter(|(_, (line, in_test))| {
            !in_test
                && (line.contains(&absolute_parent) || reaches_past_siblings(line, lower_siblings))
        })
        .map(|(index, (line, _))| (index + 1, line))
        .collect()
}

/// Whether `line` holds a `super::` that does not continue `<sibling>::` for
/// any of `lower_siblings`.
fn reaches_past_siblings(line: &str, lower_siblings: &[&str]) -> bool {
    line.match_indices("super::").any(|(at, reach)| {
        let rest = &line[at + reach.len()..];
        !lower_siblings.iter().any(|sibling| {
            rest.strip_prefix(sibling)
                .is_some_and(|after| after.starts_with("::"))
        })
    })
}
