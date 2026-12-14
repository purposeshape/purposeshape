//! The child-boundary check the partition boundary tests share: which lines
//! of a child module reach its parent outside a `#[cfg(test)]` item.

use reify_audit::source_shape::{
    BraceMode, CodeView, CommentSyntax, TEST_ONLY_STRICT, test_line_mask,
};
use std::path::{Path, PathBuf};

/// Each line, as `<path under src>:<line>: <text>`, at which a child file of
/// `src/<parent>/` reaches its parent outside a `#[cfg(test)]` item, by
/// [`parent_reaches_outside_tests`]. A child may import only the lower
/// siblings its row of `lower_siblings` names, keyed by its path under
/// `src/<parent>/`; a child with no row may import none.
///
/// Panics unless every child named in `expected` (by its path under
/// `src/<parent>/`) was read, so a renamed or moved child cannot drop out of
/// the check unnoticed.
pub fn child_offenders(
    src: &Path,
    parent: &str,
    expected: &[&str],
    lower_siblings: &[(&str, &[&str])],
) -> Vec<String> {
    let parent_dir = src.join(parent);
    let children = rust_files_under(&parent_dir);
    let names: Vec<String> = children
        .iter()
        .map(|path| {
            path.strip_prefix(&parent_dir)
                .unwrap()
                .display()
                .to_string()
        })
        .collect();
    for expected in expected {
        assert!(
            names.iter().any(|name| name == expected),
            "{parent}/{expected} is not among the children read ({names:?}), \
             so this check no longer covers the {parent} partition",
        );
    }

    children
        .iter()
        .zip(&names)
        .flat_map(|(path, name)| {
            let source = std::fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            let siblings = lower_siblings
                .iter()
                .find(|(child, _)| child == name)
                .map_or(&[][..], |(_, siblings)| *siblings);
            parent_reaches_outside_tests(&source, parent, siblings)
                .into_iter()
                .map(|(line, text)| format!("{parent}/{name}:{line}: {}", text.trim()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Every `.rs` file under `dir`, at any depth, sorted.
fn rust_files_under(dir: &Path) -> Vec<PathBuf> {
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

/// Each 1-based line of the Rust `source` of a child of module `parent` whose
/// code reaches the parent outside a `#[cfg(test)]` item, with the line's
/// text: a `crate::<parent>` path, or a `super::` not immediately followed by
/// `<sibling>::` for one of the child's `lower_siblings`. With no lower
/// siblings, every `super::` is a reach. Comments are not code, so a path
/// spelled in one is no reach.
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
        .zip(view.lines())
        .zip(in_test)
        .enumerate()
        .filter(|(_, ((_, code_line), in_test))| {
            let code = code_line.code();
            !in_test
                && (code.contains(&absolute_parent) || reaches_past_siblings(code, lower_siblings))
        })
        .map(|(index, ((line, _), _))| (index + 1, line))
        .collect()
}

/// Whether `code` holds a `super::` that does not continue `<sibling>::` for
/// any of `lower_siblings`.
fn reaches_past_siblings(code: &str, lower_siblings: &[&str]) -> bool {
    code.match_indices("super::").any(|(at, reach)| {
        let rest = &code[at + reach.len()..];
        !lower_siblings.iter().any(|sibling| {
            rest.strip_prefix(sibling)
                .is_some_and(|after| after.starts_with("::"))
        })
    })
}
