//! Holds the lexed source files of a crate and the lines a measure counts in
//! them.

use std::fs;
use std::path::{Path, PathBuf};

use super::health::{LexDefect, lex_defect};
use super::lexer::{Line, lex};

pub(super) struct SourceFile {
    pub(super) path: String,
    pub(super) lines: Vec<Line>,
    pub(super) defect: Option<LexDefect>,
}

pub(super) fn source_file(path: &str, text: &str) -> SourceFile {
    let lexed = lex(text);
    let defect = lex_defect(&lexed);
    SourceFile {
        path: path.to_string(),
        lines: lexed.lines,
        defect,
    }
}

pub(super) struct Hit {
    pub(super) path: String,
    pub(super) line: usize,
    pub(super) text: String,
}

pub(super) fn hit_lines(hits: &[Hit]) -> String {
    hits.iter()
        .map(|hit| format!("  {}:{}: {}", hit.path, hit.line, hit.text))
        .collect::<Vec<_>>()
        .join("\n")
}

fn collect_rs_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("reading directory {}: {error}", dir.display()));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|error| panic!("listing {}: {error}", dir.display()))
            .path();
        if path.is_dir() {
            collect_rs_files(&path, found);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            found.push(path);
        }
    }
}

/// `src/` and `tests/` of the crate at `crate_root` except `leave_out`:
/// crate-relative `/`-separated paths, sorted. A missing `src/` or `tests/`
/// contributes no file; a file that cannot be read panics naming it, and so does
/// a `leave_out` that names no file.
pub(super) fn read_crate_tree(crate_root: &Path, leave_out: &str) -> Vec<SourceFile> {
    let mut paths = Vec::new();
    for dir in ["src", "tests"].map(|dir| crate_root.join(dir)) {
        if dir.is_dir() {
            collect_rs_files(&dir, &mut paths);
        }
    }
    let (left_out, mut files): (Vec<_>, Vec<_>) = paths
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(crate_root)
                .expect("found under the crate root");
            let parts: Vec<_> = relative.iter().map(|part| part.to_string_lossy()).collect();
            (parts.join("/"), path)
        })
        .partition(|(relative, _)| relative == leave_out);
    assert!(
        !left_out.is_empty(),
        "the left-out path {leave_out:?} names no .rs file under src/ or tests/ of {}; \
         the measured tree would otherwise count the host's own seeds",
        crate_root.display()
    );
    files.sort();
    files
        .iter()
        .map(|(relative, path)| {
            let text = fs::read_to_string(path)
                .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
            source_file(relative, &text)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE_FILES: &[&str] = &[
        "src/lib.rs",
        "src/nested/deep.rs",
        "tests/host.rs",
        "tests/b.rs",
        "tests/notes.txt",
        "benches/x.rs",
    ];

    fn write_fixture_crate(root: &Path) {
        write_fixture_files(root, FIXTURE_FILES);
    }

    fn write_fixture_files(root: &Path, files: &[&str]) {
        for relative in files {
            let path = root.join(relative);
            fs::create_dir_all(path.parent().expect("a fixture file sits in a directory"))
                .unwrap_or_else(|error| panic!("creating the parent of {relative}: {error}"));
            fs::write(&path, "fn f() {}\n")
                .unwrap_or_else(|error| panic!("writing {relative}: {error}"));
        }
    }

    #[test]
    fn source_file_keeps_its_path_and_records_the_lex_defect_of_its_text() {
        let clean = source_file("src/a.rs", "fn f() {}");
        assert_eq!(clean.path, "src/a.rs");
        assert_eq!(clean.defect, None);
        let unclosed = source_file("src/a.rs", "let s = \"never closed;");
        assert_eq!(unclosed.defect, Some(LexDefect::EndsInsideLiteralOrComment));
    }

    #[test]
    fn read_crate_tree_reads_the_rs_files_under_src_and_tests_except_the_left_out_one() {
        let dir = crate::temp_dirs::prefixed_tempdir("adoption-ratchet-tree-");
        write_fixture_crate(dir.path());
        let tree = read_crate_tree(dir.path(), "tests/host.rs");
        let paths: Vec<&str> = tree.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["src/lib.rs", "src/nested/deep.rs", "tests/b.rs"]);
    }

    #[test]
    fn read_crate_tree_reads_a_crate_with_no_src_dir_as_holding_no_src_file() {
        let dir = crate::temp_dirs::prefixed_tempdir("adoption-ratchet-tree-");
        write_fixture_files(dir.path(), &["tests/host.rs", "tests/b.rs"]);
        let tree = read_crate_tree(dir.path(), "tests/host.rs");
        let paths: Vec<&str> = tree.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["tests/b.rs"]);
    }

    #[test]
    #[should_panic(expected = "tests/missing.rs")]
    fn read_crate_tree_panics_naming_a_leave_out_path_that_matches_no_file() {
        let dir = crate::temp_dirs::prefixed_tempdir("adoption-ratchet-tree-");
        write_fixture_crate(dir.path());
        read_crate_tree(dir.path(), "tests/missing.rs");
    }

    const GATED_TESTS: &str = "fn prod() {}\n#[cfg(test)]\nmod tests;";

    fn tree_of(files: &[(&str, &str)]) -> Vec<SourceFile> {
        resolve_test_modules(
            files
                .iter()
                .map(|&(path, text)| source_file(path, text))
                .collect(),
        )
    }

    fn gated_paths(tree: &[SourceFile]) -> Vec<&str> {
        tree.iter()
            .filter(|file| file.test_gated)
            .map(|file| file.path.as_str())
            .collect()
    }

    fn unresolved_of<'a>(tree: &'a [SourceFile], path: &str) -> &'a [UnresolvedModule] {
        &tree
            .iter()
            .find(|file| file.path == path)
            .unwrap_or_else(|| panic!("no file {path} in the tree"))
            .unresolved_modules
    }

    fn assert_all_resolved(tree: &[SourceFile]) {
        for file in tree {
            assert_eq!(file.unresolved_modules, [], "{}", file.path);
        }
    }

    #[test]
    fn source_file_alone_is_not_test_gated_and_resolves_nothing() {
        let file = source_file("src/a.rs", GATED_TESTS);
        assert!(!file.test_gated);
        assert_eq!(file.unresolved_modules, []);
    }

    #[test]
    fn a_test_gated_out_of_line_module_gates_the_file_it_resolves_to() {
        let tree = tree_of(&[
            ("src/a.rs", GATED_TESTS),
            ("src/a/tests.rs", "fn t() {}"),
            ("src/b.rs", "fn b() {}"),
        ]);
        assert_eq!(gated_paths(&tree), ["src/a/tests.rs"]);
        assert_all_resolved(&tree);
    }

    #[test]
    fn a_gated_module_resolves_beside_a_crate_root_or_mod_rs_parent_and_below_any_other() {
        let resolutions = [
            ("src/lib.rs", "src/t.rs"),
            ("src/lib.rs", "src/t/mod.rs"),
            ("src/main.rs", "src/t.rs"),
            ("src/x/mod.rs", "src/x/t.rs"),
            ("src/x/mod.rs", "src/x/t/mod.rs"),
            ("tests/host.rs", "tests/t.rs"),
            ("tests/common/mod.rs", "tests/common/t.rs"),
            ("src/x.rs", "src/x/t.rs"),
            ("src/x.rs", "src/x/t/mod.rs"),
            ("src/x/y.rs", "src/x/y/t.rs"),
            ("tests/common/z.rs", "tests/common/z/t.rs"),
        ];
        for (parent, target) in resolutions {
            let tree = tree_of(&[
                (parent, "#[cfg(test)]\nmod t;"),
                (target, "fn t() {}"),
            ]);
            assert_eq!(gated_paths(&tree), [target], "{parent} -> {target}");
            assert_all_resolved(&tree);
        }
    }

    #[test]
    fn a_gated_module_with_no_file_or_with_both_files_is_unresolved_naming_its_candidates() {
        let candidates = ["src/a/tests.rs", "src/a/tests/mod.rs"].map(String::from);
        let absent = tree_of(&[("src/a.rs", GATED_TESTS), ("src/b/tests.rs", "")]);
        assert_eq!(gated_paths(&absent), Vec::<&str>::new());
        assert_eq!(
            unresolved_of(&absent, "src/a.rs"),
            [UnresolvedModule::NoCandidateFile {
                line: 3,
                candidates: candidates.clone(),
            }]
        );
        let both = tree_of(&[
            ("src/a.rs", GATED_TESTS),
            ("src/a/tests.rs", ""),
            ("src/a/tests/mod.rs", ""),
        ]);
        assert_eq!(gated_paths(&both), Vec::<&str>::new());
        assert_eq!(
            unresolved_of(&both, "src/a.rs"),
            [UnresolvedModule::BothCandidateFiles {
                line: 3,
                candidates,
            }]
        );
    }

    #[test]
    fn every_module_declared_in_a_gated_file_is_gated_transitively() {
        let tree = tree_of(&[
            ("src/a.rs", GATED_TESTS),
            ("src/a/tests.rs", "mod helpers;\npub(crate) mod more;"),
            ("src/a/tests/helpers.rs", "mod deeper;"),
            ("src/a/tests/helpers/deeper.rs", "fn d() {}"),
            ("src/a/tests/more/mod.rs", "fn m() {}"),
            ("src/lib.rs", "mod a;\nmod ungated;"),
            ("src/ungated.rs", "mod below;"),
            ("src/ungated/below.rs", "fn u() {}"),
        ]);
        assert_eq!(
            gated_paths(&tree),
            [
                "src/a/tests.rs",
                "src/a/tests/helpers.rs",
                "src/a/tests/helpers/deeper.rs",
                "src/a/tests/more/mod.rs",
            ]
        );
        assert_all_resolved(&tree);
        let missing_below_gated = tree_of(&[
            ("src/a.rs", GATED_TESTS),
            ("src/a/tests.rs", "fn t() {}\nmod helpers;"),
        ]);
        assert_eq!(
            unresolved_of(&missing_below_gated, "src/a/tests.rs"),
            [UnresolvedModule::NoCandidateFile {
                line: 2,
                candidates: ["src/a/tests/helpers.rs", "src/a/tests/helpers/mod.rs"]
                    .map(String::from),
            }]
        );
    }

    #[test]
    fn a_path_attribute_or_an_enclosing_inline_module_leaves_a_gated_module_unresolved() {
        // Each module follows a one-line `fn before() {}`; the number is the line of its `mod`.
        let path_attributes = [
            ("#[cfg(test)]\n#[path = \"other.rs\"]\nmod tests;", 4),
            ("#[cfg(test)] #[path = \"other.rs\"] mod tests;", 2),
            ("#[path = \"other.rs\"]\n#[cfg(test)]\n/// documented\nmod tests;", 5),
        ];
        for (module, line) in path_attributes {
            let text = format!("fn before() {{}}\n{module}");
            let tree = tree_of(&[("src/a.rs", &text), ("src/a/tests.rs", "")]);
            assert_eq!(gated_paths(&tree), Vec::<&str>::new(), "{module:?}");
            assert_eq!(
                unresolved_of(&tree, "src/a.rs"),
                [UnresolvedModule::PathAttribute { line }],
                "{module:?}"
            );
        }
        let nested_in_inline_modules = [
            ("mod outer {\n    #[cfg(test)]\n    mod tests;\n}", 4),
            ("#[cfg(test)]\nmod tests {\n    mod nested;\n}", 4),
        ];
        for (module, line) in nested_in_inline_modules {
            let text = format!("fn before() {{}}\n{module}");
            let tree = tree_of(&[
                ("src/a.rs", &text),
                ("src/a/tests.rs", ""),
                ("src/a/nested.rs", ""),
            ]);
            assert_eq!(gated_paths(&tree), Vec::<&str>::new(), "{module:?}");
            assert_eq!(
                unresolved_of(&tree, "src/a.rs"),
                [UnresolvedModule::InsideInlineModule { line }],
                "{module:?}"
            );
        }
    }

    #[test]
    fn modules_that_are_not_test_gated_out_of_line_declarations_gate_nothing() {
        let not_gated = [
            "#[cfg(test)]\nmod tests {}",
            "#[cfg(test)]\nuse crate::tests;",
            "#[cfg(test)]\nfn tests() {}\nmod tests;",
            "mod tests;",
            "#[cfg(unix)]\nmod tests;",
            "// #[cfg(test)]\n// mod tests;",
            "const S: &str = \"#[cfg(test)] mod tests;\";",
        ];
        for text in not_gated {
            let tree = tree_of(&[("src/a.rs", text), ("src/a/tests.rs", "")]);
            assert_eq!(gated_paths(&tree), Vec::<&str>::new(), "{text:?}");
            assert_all_resolved(&tree);
        }
    }

    #[test]
    fn read_crate_tree_gates_the_target_of_a_test_gated_out_of_line_module() {
        let dir = crate::temp_dirs::prefixed_tempdir("adoption-ratchet-tree-");
        let files = [
            ("src/lib.rs", "mod a;"),
            ("src/a.rs", GATED_TESTS),
            ("src/a/tests.rs", "fn t() {}"),
            ("tests/host.rs", ""),
        ];
        for (relative, text) in files {
            let path = dir.path().join(relative);
            fs::create_dir_all(path.parent().expect("a fixture file sits in a directory"))
                .unwrap_or_else(|error| panic!("creating the parent of {relative}: {error}"));
            fs::write(&path, text).unwrap_or_else(|error| panic!("writing {relative}: {error}"));
        }
        let tree = read_crate_tree(dir.path(), "tests/host.rs");
        assert_eq!(gated_paths(&tree), ["src/a/tests.rs"]);
        assert_all_resolved(&tree);
    }
}
