//! Holds the lexed source files of a crate and the lines a measure counts in
//! them.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use super::health::{LexDefect, lex_defect};
use super::items::{
    TEST_ITEMS, leading_identifier, out_of_line_module_name, skipped_lines, split_attributes,
};
use super::lexer::{Line, lex, nesting_after};

pub(super) struct SourceFile {
    pub(super) path: String,
    pub(super) lines: Vec<Line>,
    pub(super) defect: Option<LexDefect>,
    /// Whether the whole file is test code: the body of a `#[cfg(test)]` module
    /// declared out of line, or of a module declared in such a file.
    pub(super) test_gated: bool,
    /// The modules this file declares out of line in test code that resolve to
    /// no one file of the tree.
    pub(super) unresolved_modules: Vec<UnresolvedModule>,
}

pub(super) fn source_file(path: &str, text: &str) -> SourceFile {
    let lexed = lex(text);
    let defect = lex_defect(&lexed);
    SourceFile {
        path: path.to_string(),
        lines: lexed.lines,
        defect,
        test_gated: false,
        unresolved_modules: Vec::new(),
    }
}

/// Why a module declared out of line in test code, at 1-based `line`, resolves
/// to no one file. A row could then read its body as production code.
#[derive(Debug, PartialEq)]
pub(super) enum UnresolvedModule {
    NoCandidateFile {
        line: usize,
        candidates: [String; 2],
    },
    BothCandidateFiles {
        line: usize,
        candidates: [String; 2],
    },
    /// A `#[path = ..]` attribute names the file; the resolver does not follow it.
    PathAttribute { line: usize },
    /// An enclosing inline `mod` joins the file's path; the resolver does not model it.
    InsideInlineModule { line: usize },
}

impl fmt::Display for UnresolvedModule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const RULE: &str = "beside a crate root or a mod.rs, below the stem of any other file";
        match self {
            Self::NoCandidateFile {
                line,
                candidates: [file, mod_rs],
            } => write!(
                f,
                "line {line}: neither {file} nor {mod_rs} ({RULE}) is in the crate tree"
            ),
            Self::BothCandidateFiles {
                line,
                candidates: [file, mod_rs],
            } => write!(
                f,
                "line {line}: both {file} and {mod_rs} ({RULE}) are in the crate tree"
            ),
            Self::PathAttribute { line } => write!(
                f,
                "line {line}: a #[path] attribute names its file, and the resolver does not follow it"
            ),
            Self::InsideInlineModule { line } => write!(
                f,
                "line {line}: an enclosing inline `mod` joins its file's path, and the resolver \
                 does not model that"
            ),
        }
    }
}

/// A `mod name;` declaration in test code.
struct Declaration<'a> {
    name: &'a str,
    line: usize,
    has_path_attribute: bool,
    inside_inline_module: bool,
}

/// `files` with their out-of-line test code resolved: the file a `#[cfg(test)]
/// mod name;` resolves to is `test_gated`, and so, to a fixpoint, is the file of
/// every module declared in a gated file. A declaration in test code that
/// resolves to no one file is recorded on the file declaring it.
pub(super) fn resolve_test_modules(files: Vec<SourceFile>) -> Vec<SourceFile> {
    let (gated, unresolved) = test_module_resolution(&files);
    files
        .into_iter()
        .zip(gated)
        .zip(unresolved)
        .map(|((file, test_gated), unresolved_modules)| SourceFile {
            test_gated,
            unresolved_modules,
            ..file
        })
        .collect()
}

/// Per file of `files`: whether it is test-gated, and its unresolved declarations.
fn test_module_resolution(files: &[SourceFile]) -> (Vec<bool>, Vec<Vec<UnresolvedModule>>) {
    let index: BTreeMap<&str, usize> = files
        .iter()
        .enumerate()
        .map(|(at, file)| (file.path.as_str(), at))
        .collect();
    let mut gated = vec![false; files.len()];
    let mut pending: Vec<usize> = (0..files.len()).collect();
    while let Some(from) = pending.pop() {
        for declaration in declarations_in_test_code(&files[from], gated[from]) {
            if let Ok(target) = resolve(&files[from].path, &declaration, &index)
                && !gated[target]
            {
                gated[target] = true;
                pending.push(target);
            }
        }
    }
    let unresolved = files
        .iter()
        .zip(&gated)
        .map(|(file, &test_gated)| {
            declarations_in_test_code(file, test_gated)
                .iter()
                .filter_map(|declaration| resolve(&file.path, declaration, &index).err())
                .collect()
        })
        .collect();
    (gated, unresolved)
}

/// The `mod name;` declarations of `file` that are test code: those inside a
/// `TEST_ITEMS` item, or every one when the whole file is test-gated.
fn declarations_in_test_code(file: &SourceFile, test_gated: bool) -> Vec<Declaration<'_>> {
    let in_test_item = skipped_lines(&file.lines, TEST_ITEMS);
    let mut depth = 0;
    let mut declarations = Vec::new();
    for (index, line) in file.lines.iter().enumerate() {
        let depth_at_start = depth;
        depth = line.code.chars().fold(depth, nesting_after);
        if !(test_gated || in_test_item[index]) {
            continue;
        }
        if let Some(name) = out_of_line_module_name(&line.code) {
            declarations.push(Declaration {
                name,
                line: index + 1,
                has_path_attribute: has_path_attribute(&file.lines[..=index]),
                inside_inline_module: depth_at_start > 0,
            });
        }
    }
    declarations
}

/// Whether a `#[path = ..]` attribute stands in front of the item on the last of
/// `lines`: on that line, or on the attribute-only or comment-only lines above it.
fn has_path_attribute(lines: &[Line]) -> bool {
    let Some((item, above)) = lines.split_last() else {
        return false;
    };
    let attribute_lines = above
        .iter()
        .rev()
        .map(|line| line.code.as_str())
        .take_while(|code| split_attributes(code).1.is_empty());
    std::iter::once(item.code.as_str())
        .chain(attribute_lines)
        .flat_map(|code| split_attributes(code).0)
        .any(|attribute| leading_identifier(attribute["#[".len()..].trim_start()) == "path")
}

/// The index in `index` of the one file `declaration` in `declaring` resolves to.
fn resolve(
    declaring: &str,
    declaration: &Declaration,
    index: &BTreeMap<&str, usize>,
) -> Result<usize, UnresolvedModule> {
    let line = declaration.line;
    if declaration.has_path_attribute {
        return Err(UnresolvedModule::PathAttribute { line });
    }
    if declaration.inside_inline_module {
        return Err(UnresolvedModule::InsideInlineModule { line });
    }
    let candidates = candidate_paths(declaring, declaration.name);
    let found: Vec<usize> = candidates
        .iter()
        .filter_map(|candidate| index.get(candidate.as_str()).copied())
        .collect();
    match found.as_slice() {
        [target] => Ok(*target),
        [] => Err(UnresolvedModule::NoCandidateFile { line, candidates }),
        _ => Err(UnresolvedModule::BothCandidateFiles { line, candidates }),
    }
}

/// The two files rustc may read the body of `mod name;` in `declaring` from.
fn candidate_paths(declaring: &str, name: &str) -> [String; 2] {
    let dir = child_module_dir(declaring);
    [format!("{dir}{name}.rs"), format!("{dir}{name}/mod.rs")]
}

/// The directory, ending in `/`, holding the files of `path`'s child modules:
/// beside a crate root or a `mod.rs`, and below the stem of any other file.
fn child_module_dir(path: &str) -> String {
    let (parent, file_name) = path.rsplit_once('/').unwrap_or(("", path));
    match is_crate_root(path) || file_name == "mod.rs" {
        true => format!("{parent}/"),
        false => format!("{parent}/{}/", file_name.trim_end_matches(".rs")),
    }
}

/// Whether `path` is a crate root at one of Cargo's target-discovery places:
/// the library, the main binary, a `src/bin/` binary, or an integration test.
fn is_crate_root(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    matches!(
        parts.as_slice(),
        ["src", "lib.rs" | "main.rs"]
            | ["src", "bin", _]
            | ["src", "bin", _, "main.rs"]
            | ["tests", _]
            | ["tests", _, "main.rs"]
    )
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
/// crate-relative `/`-separated paths, sorted, with their out-of-line test code
/// resolved. A missing `src/` or `tests/` contributes no file; a file that
/// cannot be read panics naming it, and so does a `leave_out` that names no file.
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
    let lexed = files
        .iter()
        .map(|(relative, path)| {
            let text = fs::read_to_string(path)
                .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
            source_file(relative, &text)
        })
        .collect();
    resolve_test_modules(lexed)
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
            ("src/bin/tool.rs", "src/bin/t.rs"),
            ("src/bin/tool/main.rs", "src/bin/tool/t.rs"),
            ("src/x/mod.rs", "src/x/t.rs"),
            ("src/x/mod.rs", "src/x/t/mod.rs"),
            ("tests/host.rs", "tests/t.rs"),
            ("tests/suite/main.rs", "tests/suite/t.rs"),
            ("tests/common/mod.rs", "tests/common/t.rs"),
            ("src/x.rs", "src/x/t.rs"),
            ("src/x.rs", "src/x/t/mod.rs"),
            ("src/x/y.rs", "src/x/y/t.rs"),
            ("src/x/main.rs", "src/x/main/t.rs"),
            ("src/bin/tool/helper.rs", "src/bin/tool/helper/t.rs"),
            ("tests/common/z.rs", "tests/common/z/t.rs"),
        ];
        for (parent, target) in resolutions {
            let tree = tree_of(&[(parent, "#[cfg(test)]\nmod t;"), (target, "fn t() {}")]);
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
    fn an_unresolved_module_displays_its_line_and_the_resolution_rule_that_failed() {
        let candidates = ["src/a/t.rs", "src/a/t/mod.rs"].map(String::from);
        let displayed = [
            (
                UnresolvedModule::NoCandidateFile {
                    line: 3,
                    candidates: candidates.clone(),
                },
                ["line 3", "src/a/t.rs", "src/a/t/mod.rs", "neither"],
            ),
            (
                UnresolvedModule::BothCandidateFiles {
                    line: 4,
                    candidates,
                },
                ["line 4", "src/a/t.rs", "src/a/t/mod.rs", "both"],
            ),
            (
                UnresolvedModule::PathAttribute { line: 5 },
                ["line 5", "#[path]", "does not follow", "attribute"],
            ),
            (
                UnresolvedModule::InsideInlineModule { line: 6 },
                ["line 6", "inline `mod`", "does not model", "path"],
            ),
        ];
        for (unresolved, fragments) in displayed {
            let shown = unresolved.to_string();
            for fragment in fragments {
                assert!(
                    shown.contains(fragment),
                    "{fragment:?} missing from {shown:?}"
                );
            }
        }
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
            (
                "#[path = \"other.rs\"]\n#[cfg(test)]\n/// documented\nmod tests;",
                5,
            ),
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
