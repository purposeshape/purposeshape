//! Finds the edges among a module's child files that point up its layer order.

use super::items::{
    TEST_ITEMS, after_item_keyword, leading_identifier, skipped_lines, split_attributes,
};
use super::lexer::{Line, is_ident_char, nesting_after};
use super::source::{Hit, SourceFile};

/// A module's child files as layers, each of which may name a lower or equal
/// layer and never a higher one or the parent.
#[derive(Clone, Copy)]
pub struct Layers {
    /// The directory holding the child files, ending in `/`: `src/solver/`.
    pub dir: &'static str,
    /// The parent module's absolute path: `crate::solver`.
    pub parent_path: &'static str,
    /// The child module names, lowest layer first.
    pub order: &'static [&'static str],
}

impl Layers {
    fn rank(&self, layer: &str) -> Option<usize> {
        self.order.iter().position(|listed| *listed == layer)
    }

    /// The child module whose file `path` is: a `.rs` directly in `dir`.
    fn child_of<'a>(&self, path: &'a str) -> Option<&'a str> {
        let stem = path.strip_prefix(self.dir)?.strip_suffix(".rs")?;
        (!stem.contains('/')).then_some(stem)
    }

    fn order_text(&self) -> String {
        self.order.join(" < ")
    }
}

/// What a `super::` or `<parent_path>::` path names next.
enum Reference<'a> {
    Layer(&'a str),
    Parent(&'a str),
}

/// One hit per edge out of a child file of `layers.dir` that the order does not
/// allow: an import of a higher layer, a reach into the parent, a child file the
/// order does not list, and a module nested in a layer, whose own `super::`
/// paths cannot be attributed. Test items and test-gated files are left out.
pub(super) fn upward_edges(layers: &Layers, files: &[SourceFile]) -> Vec<Hit> {
    files
        .iter()
        .filter(|file| !file.test_gated)
        .filter_map(|file| Some((file, layers.child_of(&file.path)?)))
        .flat_map(|(file, child)| hits_in_child(layers, file, child))
        .collect()
}

fn hit(file: &SourceFile, line: usize, text: String) -> Hit {
    Hit {
        path: file.path.clone(),
        line,
        text,
    }
}

fn hits_in_child(layers: &Layers, file: &SourceFile, child: &str) -> Vec<Hit> {
    let Some(rank) = layers.rank(child) else {
        let text = format!(
            "{child} (a child of {} that the layer order {} does not list)",
            layers.parent_path,
            layers.order_text()
        );
        return vec![hit(file, 1, text)];
    };
    let in_test = skipped_lines(&file.lines, TEST_ITEMS);
    let nested = nested_modules(&file.lines, &in_test);
    let headers: Vec<&str> = nested.iter().map(|&(_, header, _)| header).collect();
    let in_nested = skipped_lines(&file.lines, &headers);
    let module_hits = nested.iter().map(|&(index, _, name)| {
        let text =
            format!("{child}: mod {name} nested in a layer (its paths cannot be attributed)");
        hit(file, index + 1, text)
    });
    let code = counted_code(&file.lines, |index| in_test[index] || in_nested[index]);
    let edge_hits = references(&code, layers)
        .into_iter()
        .filter_map(|(offset, reference)| {
            let text = edge_text(layers, child, rank, reference)?;
            Some(hit(file, code[..offset].matches('\n').count() + 1, text))
        });
    let mut hits: Vec<Hit> = module_hits.chain(edge_hits).collect();
    hits.sort_by_key(|hit| hit.line);
    hits
}

/// The modules declared outside test items, as `(line index, header, name)`.
fn nested_modules<'a>(lines: &'a [Line], in_test: &[bool]) -> Vec<(usize, &'a str, &'a str)> {
    lines
        .iter()
        .enumerate()
        .filter(|&(index, _)| !in_test[index])
        .filter_map(|(index, line)| {
            let (header, name) = module_header(&line.code)?;
            Some((index, header, name))
        })
        .collect()
}

/// The hit text for `reference` out of layer `child` at `rank`; none for an
/// edge the order allows.
fn edge_text(layers: &Layers, child: &str, rank: usize, reference: Reference) -> Option<String> {
    match reference {
        Reference::Layer(to) if layers.rank(to) > Some(rank) => {
            Some(format!("{child} -> {to} (upward: {})", layers.order_text()))
        }
        Reference::Layer(_) => None,
        Reference::Parent(segment) => Some(format!(
            "{child} -> {} (a reach into the parent: {segment})",
            layers.parent_path
        )),
    }
}

/// The code view of `lines` joined by newlines, with each `left_out` line empty.
fn counted_code(lines: &[Line], left_out: impl Fn(usize) -> bool) -> String {
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| match left_out(index) {
            true => "",
            false => line.code.as_str(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The header through the name, and the name, of the module `code` declares.
fn module_header(code: &str) -> Option<(&str, &str)> {
    let (_, item) = split_attributes(code);
    let after_keyword = after_item_keyword(item, "mod")?;
    let name = leading_identifier(after_keyword);
    let header_end = item.len() - after_keyword.len() + name.len();
    (!name.is_empty()).then(|| (&item[..header_end], name))
}

/// Each reference in `code` through `super::` or `layers.parent_path::`, as the
/// byte offset of the segment that follows and what it names. A `super::` that
/// continues a `::` path, and a `super::super::` chain, leave the layers.
fn references<'a>(code: &'a str, layers: &Layers) -> Vec<(usize, Reference<'a>)> {
    let parent_prefix = format!("{}::", layers.parent_path);
    let mut found = Vec::new();
    for prefix in ["super::", parent_prefix.as_str()] {
        for (at, _) in code.match_indices(prefix) {
            let before = &code[..at];
            let continues_path = before.chars().next_back().is_some_and(is_ident_char)
                || before.trim_end().ends_with("::");
            if continues_path {
                continue;
            }
            found.extend(segment_references(code, at + prefix.len(), layers));
        }
    }
    found.sort_by_key(|&(offset, _)| offset);
    found
}

/// What the path segment starting at byte `start` of `code` names: one layer or
/// parent reference, one per top-level entry of a `{..}` group, or none for `super`.
fn segment_references<'a>(
    code: &'a str,
    start: usize,
    layers: &Layers,
) -> Vec<(usize, Reference<'a>)> {
    let after = &code[start..];
    let start = start + (after.len() - after.trim_start().len());
    match code[start..].strip_prefix('{') {
        Some(group) => group_entries(group)
            .into_iter()
            .filter_map(|(offset, entry)| {
                Some((start + 1 + offset, entry_reference(entry, layers)?))
            })
            .collect(),
        None => entry_reference(&code[start..], layers)
            .map(|reference| (start, reference))
            .into_iter()
            .collect(),
    }
}

/// The non-empty top-level comma entries of the group whose `{` was just
/// consumed, each with its byte offset in `group`.
fn group_entries(group: &str) -> Vec<(usize, &str)> {
    let mut entries = Vec::new();
    let mut depth = 1;
    let mut entry_start = 0;
    for (offset, c) in group.char_indices() {
        depth = nesting_after(depth, c);
        let ends_entry = (c == ',' && depth == 1) || depth == 0;
        if ends_entry {
            entries.push((entry_start, &group[entry_start..offset]));
            entry_start = offset + 1;
        }
        if depth == 0 {
            break;
        }
    }
    entries
        .into_iter()
        .filter_map(|(offset, entry)| {
            let trimmed = entry.trim_start();
            let offset = offset + entry.len() - trimmed.len();
            (!trimmed.trim_end().is_empty()).then_some((offset, trimmed))
        })
        .collect()
}

/// What a path that starts with `text` names below `super::`: a listed layer,
/// nothing for a `super` chain, and the parent for anything else.
fn entry_reference<'a>(text: &'a str, layers: &Layers) -> Option<Reference<'a>> {
    let name = leading_identifier(text);
    match name {
        "super" => None,
        _ if layers.rank(name).is_some() => Some(Reference::Layer(name)),
        "" => Some(Reference::Parent(text.get(..1).unwrap_or(""))),
        _ => Some(Reference::Parent(name)),
    }
}

#[cfg(test)]
mod tests {
    use super::super::source::{SourceFile, resolve_test_modules, source_file};
    use super::*;

    const SOLVER: Layers = Layers {
        dir: "src/solver/",
        parent_path: "crate::solver",
        order: &[
            "residual",
            "derive",
            "cost",
            "floor",
            "core",
            "tradeoff",
            "uniqueness",
        ],
    };

    fn hits_of(files: &[(&str, &str)]) -> Vec<String> {
        let tree: Vec<SourceFile> = files
            .iter()
            .map(|&(path, text)| source_file(path, text))
            .collect();
        upward_edges(&SOLVER, &tree)
            .iter()
            .map(|hit| format!("{}:{}: {}", hit.path, hit.line, hit.text))
            .collect()
    }

    fn hit_count(path: &str, text: &str) -> usize {
        hits_of(&[(path, text)]).len()
    }

    fn assert_one_hit_containing(path: &str, text: &str, fragment: &str) {
        let hits = hits_of(&[(path, text)]);
        assert!(
            matches!(hits.as_slice(), [hit] if hit.contains(fragment)),
            "{text:?} in {path}: expected one hit containing {fragment:?}, got {hits:?}"
        );
    }

    #[test]
    fn an_import_of_a_higher_layer_is_one_hit_naming_the_edge_and_a_lower_one_is_none() {
        assert_one_hit_containing(
            "src/solver/floor.rs",
            "fn before() {}\nuse super::core::solve_core;",
            "src/solver/floor.rs:2: floor -> core",
        );
        assert_eq!(hit_count("src/solver/core.rs", "use super::floor::x;"), 0);
        assert_eq!(hit_count("src/solver/floor.rs", "use super::floor::x;"), 0);
        assert_eq!(
            hit_count(
                "src/solver/uniqueness.rs",
                "fn f() { super::residual::r(); }"
            ),
            0
        );
    }

    #[test]
    fn an_absolute_path_through_the_parent_is_an_edge_like_a_super_path() {
        assert_one_hit_containing(
            "src/solver/floor.rs",
            "use crate::solver::core::x;",
            "floor -> core",
        );
        assert_eq!(
            hit_count("src/solver/core.rs", "use crate::solver::floor::x;"),
            0
        );
        assert_eq!(
            hit_count("src/solver/floor.rs", "use other_crate::solver::core::x;"),
            0
        );
    }

    #[test]
    fn a_grouped_import_counts_each_upward_entry_even_across_lines() {
        assert_one_hit_containing(
            "src/solver/cost.rs",
            "use super::{residual::a, tradeoff::b};",
            "cost -> tradeoff",
        );
        assert_one_hit_containing(
            "src/solver/cost.rs",
            "use super::{\n    residual::a,\n    tradeoff::{b, c},\n};",
            "src/solver/cost.rs:3: cost -> tradeoff",
        );
        let two_upward = "use crate::solver::{core::x, residual::{a, b}, uniqueness::y};";
        assert_eq!(hit_count("src/solver/cost.rs", two_upward), 2);
    }

    #[test]
    fn test_code_comments_strings_outer_chains_and_files_outside_the_layers_are_ignored() {
        let ignored_in_floor = [
            "#[cfg(test)]\nmod tests {\n    use crate::solver::core::x;\n}",
            "#[cfg(test)]\nuse super::core::x;",
            "// use super::core::x;",
            "/// see super::core::solve_core\nfn f() {}",
            "const S: &str = \"super::core::x\";",
            "use super::super::core::x;",
            "use super::super::DimensionalSolver;",
        ];
        for text in ignored_in_floor {
            assert_eq!(hit_count("src/solver/floor.rs", text), 0, "{text:?}");
        }
        let outside_the_layers = [
            "src/registry.rs",
            "src/solver.rs",
            "src/solver/core/helpers.rs",
            "src/solver/uniqueness/tests.rs",
            "tests/solver_integration.rs",
        ];
        for path in outside_the_layers {
            assert_eq!(
                hit_count(
                    path,
                    "use crate::solver::uniqueness::x;\nuse super::DimensionalSolver;"
                ),
                0,
                "{path}"
            );
        }
    }

    #[test]
    fn a_test_gated_child_file_is_ignored() {
        let tree = resolve_test_modules(vec![
            source_file("src/solver.rs", "#[cfg(test)]\nmod tests;"),
            source_file(
                "src/solver/tests.rs",
                "use crate::solver::DimensionalSolver;",
            ),
        ]);
        assert_eq!(upward_edges(&SOLVER, &tree).len(), 0);
    }

    #[test]
    fn an_unlisted_child_a_reach_into_the_parent_and_a_nested_module_are_each_one_hit() {
        assert_one_hit_containing("src/solver/bounds.rs", "fn b() {}", "src/solver/bounds.rs");
        let parent_reaches = [
            "use super::DimensionalSolver;",
            "use super::*;",
            "use super::{self, residual::a};",
            "use super::{residual::a, *};",
            "fn f() -> crate::solver::DimensionalSolver { todo() }",
            "use crate::solver::*;",
        ];
        for text in parent_reaches {
            assert_one_hit_containing("src/solver/floor.rs", text, "floor -> crate::solver");
        }
        let nested_modules = [
            "mod inner {\n    use super::core::x;\n}",
            "pub(crate) mod inner {}",
            "mod inner;",
        ];
        for text in nested_modules {
            assert_one_hit_containing("src/solver/floor.rs", text, "mod inner");
        }
    }
}
