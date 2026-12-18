#!/usr/bin/env python3
"""Construct ratchets for the tooling front end's extraction leaves.

PRD docs/prds/v0_6/tooling-front-end.md §6 decision 7 / §10 α; engine in
tests/infra/rust_construct_ratchet.py, whose contract suite is
tests/infra/test_rust_construct_ratchet.py. The discovered member is the wrapper
tests/infra/test_tooling_front_end_ratchet.sh. Run this file directly to print
each row's measured count.
"""

import re
import sys
import unittest
from pathlib import Path
from typing import NamedTuple

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]

sys.path.insert(0, str(INFRA_DIR))

import rust_construct_ratchet as rcr  # noqa: E402
from rust_construct_ratchet_fixtures import (  # noqa: E402
    TempRoot, appended_sample, cfg_test_module, reverted_edit, rust_fn, write_file)

LSP_SOURCES = "crates/reify-lsp/src/**/*.rs"
CLI_SOURCES = "crates/reify-cli/src/**/*.rs"
RUST_SOURCES = "crates/*/src/**/*.rs"
GUI_SOURCES = "gui/src-tauri/src/**/*.rs"
# Files a parent declares `#[cfg(test)] mod x;`, which the lexer cannot see.
TEST_ONLY_NAMES = ("*tests.rs", "*test_support*.rs", "*fixture.rs", "*fixtures.rs")
TEST_ONLY_TREES = ("gui/src-tauri/src/tests/", "crates/reify-test-support/")
LSP_METHOD_HOME = "crates/reify-lsp/src/lsp_method.rs"


def production(root, globs, excluded=()):
    """The files the globs match, minus the test-only trees and names and `excluded`."""
    return rcr.scan_set(root, globs, TEST_ONLY_TREES + excluded, TEST_ONLY_NAMES)


# In the CODE view a literal argument reads `""`, so the look-ahead keeps fixed
# placeholder names ("test", "_target") out; an argument on the next line counts.
MODULE_PATH_FROM_NAME = re.compile(r'\bModulePath::single\((?!\s*")')
STDLIB_ROOT_LITERAL = re.compile(r'"crates/reify-compiler/stdlib"')
IMPORT_RESOLVER_CALL = re.compile(r'\.resolve_import_path\(')
LSP_METHOD_LITERAL = re.compile(r'"(?:textDocument/[A-Za-z/]*|initialized?|shutdown|exit)"')
# A single-line arm reading its own binding's member list; `\b` keeps
# `CompiledDeclaration` out, and the lazy `.*?` ends each match at its own arm.
MEMBER_LIST_ARM = re.compile(r'\bDeclaration::[A-Z]\w*\(\s*(\w+)\s*\)\s*=>.*?\b\1\.members\b')
# A call of any of reify_compiler's public compile entries: the program entries,
# every `compile_with_stdlib*` / `compile_with_prelude*` variant, the
# `module_dag::compile_project*` family, `ModuleDag::compile_module`,
# `compile_source_unit`, and `compile` itself, path-qualified or bare after a
# `use reify_compiler::compile`. The `fn ` look-behinds keep a definition of one
# of those names out; `\b` keeps a longer name ending in one out, and a bare
# `compile(` counts only with no `.`, `::` or name before it, so another
# type's `compile` method or associated fn stays out.
COMPILE_ENTRY_CALL = re.compile(
    r'(?<!\bfn )\b(?:compile_program(?:_with_parsed_entry)?|compile_detached_entry'
    r'|compile_single_file|compile_with_(?:stdlib|prelude)\w*|compile_project\w*'
    r'|compile_module|compile_source_unit)\s*\('
    r'|\breify_compiler::compile\s*\('
    r'|(?<!\bfn )(?<![.:\w])compile\s*\(')


def rows(root):
    return (
        rcr.Row(row_id="front-end-module-path-lsp",
                construct=MODULE_PATH_FROM_NAME,
                view=rcr.View.CODE,
                paths=production(root, (LSP_SOURCES,)),
                baseline=0, target=0,
                lowered_by="γ #8778: document_parse::document_module_path over "
                           "reify_compiler::module_path_for_entry is reify-lsp's one "
                           "URI-to-ModulePath home"),
        rcr.Row(row_id="front-end-module-path-cli",
                construct=MODULE_PATH_FROM_NAME,
                view=rcr.View.CODE,
                paths=production(root, (CLI_SOURCES,)),
                baseline=1, target=0,
                lowered_by="#11574 (reify-cli's module_path_for_file onto γ #8778's "
                           "module_path_for_entry)"),
        rcr.Row(row_id="stdlib-root-literal",
                construct=STDLIB_ROOT_LITERAL,
                view=rcr.View.STARTS_IN_CODE,
                paths=production(root, (RUST_SOURCES, GUI_SOURCES)),
                baseline=1, target=1,
                lowered_by="μ #8769 (reify_compiler::module_dag::dev_stdlib_root "
                           "is the one home)"),
        rcr.Row(row_id="stdlib-import-resolver",
                construct=IMPORT_RESOLVER_CALL,
                view=rcr.View.CODE,
                paths=production(root, (LSP_SOURCES,)),
                baseline=1, target=1,
                lowered_by="μ #8769 (one import_resolver over the stdlib root "
                           "resolved at initialize)"),
        rcr.Row(row_id="lsp-method-literal",
                construct=LSP_METHOD_LITERAL,
                view=rcr.View.STARTS_IN_CODE,
                paths=production(root, (LSP_SOURCES, GUI_SOURCES), (LSP_METHOD_HOME,)),
                baseline=1, target=1,
                lowered_by="κ #8760 (LspMethod); 1 held: gui debug_server.rs's MCP "
                           "`initialize`, an MCP method, not an LSP one"),
        rcr.Row(row_id="member-list-arm",
                construct=MEMBER_LIST_ARM,
                view=rcr.View.CODE,
                paths=production(root, (LSP_SOURCES,)),
                baseline=0, target=0,
                lowered_by="η #8772: Declaration::member_scopes; reify-lsp holds no "
                           "member-list arm"),
        rcr.Row(row_id="front-end-compile-entry-lsp",
                construct=COMPILE_ENTRY_CALL,
                view=rcr.View.CODE,
                paths=production(root, (LSP_SOURCES,)),
                baseline=2, target=2,
                lowered_by="γ₂ #9326: analysis::analyse holds reify-lsp's only compile, "
                           "as its file route and its detached route"),
    )


MODULE_PATH_FROM_URI = "let p = ModulePath::single(module_name_from_uri(uri));"
STDLIB_ROOT_JOIN = 'let s = root.join("crates/reify-compiler/stdlib");'
IMPORT_RESOLVE = "let path = resolver.resolve_import_path(import_path).ok()?;"
HOVER_ARM = '"textDocument/hover" => handle(params),'
STRUCTURE_MEMBERS_ARM = "Declaration::Structure(s) => &s.members,"
COMPILE_PROGRAM_CALL = "let p = program::compile_program(entry, text, &resolver, cfg, &checker);"

FIXTURE_LINES = {
    "front-end-module-path-lsp": "    " + MODULE_PATH_FROM_URI,
    "front-end-module-path-cli": "    " + MODULE_PATH_FROM_URI,
    "stdlib-root-literal": "    " + STDLIB_ROOT_JOIN,
    "stdlib-import-resolver": "    " + IMPORT_RESOLVE,
    "lsp-method-literal": "            " + HOVER_ARM,
    "member-list-arm": "        " + STRUCTURE_MEMBERS_ARM,
    "front-end-compile-entry-lsp": "    " + COMPILE_PROGRAM_CALL,
}

LSP_SRC = "crates/reify-lsp/src/"
CLI_SRC = "crates/reify-cli/src/"
LSP_FILE = LSP_SRC + "demo.rs"
CLI_FILE = CLI_SRC + "demo.rs"
GUI_FILE = "gui/src-tauri/src/demo.rs"
# Every row's scan keeps at least one of these, since a Row needs a path.
SCOPE_FILES = (LSP_FILE, CLI_FILE, GUI_FILE)


def sample_file(row_id):
    return {"front-end-module-path-lsp": LSP_FILE,
            "front-end-module-path-cli": CLI_FILE,
            "stdlib-root-literal": LSP_FILE,
            "stdlib-import-resolver": LSP_FILE,
            "lsp-method-literal": LSP_FILE,
            "member-list-arm": LSP_FILE,
            "front-end-compile-entry-lsp": LSP_FILE}[row_id]


def write_twin(root, short_by=0):
    """Every row's scope, holding max(baseline - short_by, 0) samples per row."""
    for rel in SCOPE_FILES:
        write_file(root, rel, rust_fn())
    for row in rows(root):
        samples = [FIXTURE_LINES[row.row_id]] * max(row.baseline - short_by, 0)
        if samples:
            write_file(root, sample_file(row.row_id), rust_fn(*samples), mode="a")


def evaluate_by_id(root):
    return {result.row.row_id: result for result in rcr.evaluate(rows(root), root)}


def evaluate_row(root, row_id):
    (result,) = rcr.evaluate([row for row in rows(root) if row.row_id == row_id], root)
    return result


class EveryRowHasAFlagClearFixture(TempRoot):

    def test_fixture_ids_match_row_ids(self):
        write_twin(self.root)
        self.assertEqual(sorted(row.row_id for row in rows(self.root)), sorted(FIXTURE_LINES))


class RowsFlagAndClear(TempRoot):

    def test_clean_twin_at_baseline_is_green(self):
        write_twin(self.root)
        results = evaluate_by_id(self.root)
        self.assertEqual(sorted(results), sorted(FIXTURE_LINES))
        for row_id, result in results.items():
            with self.subTest(row_id):
                self.assertEqual(result.count, result.row.baseline)
                self.assertIsNone(result.violation, result.violation)

    def test_one_more_in_a_scanned_file_reds(self):
        write_twin(self.root)
        for row_id, line in FIXTURE_LINES.items():
            with self.subTest(row_id):
                with appended_sample(self.root, sample_file(row_id), line) as location:
                    result = evaluate_row(self.root, row_id)
                self.assertEqual(result.count, result.row.baseline + 1)
                self.assertIsNotNone(result.violation)
                self.assertIn(row_id, result.violation)
                self.assertIn(location, result.violation)


class VacuityFloor(TempRoot):
    """A twin short of a row's positive baseline reds that row; a row lowered
    to 0 has no floor and stays green."""

    def test_a_twin_short_of_a_positive_baseline_reds_that_row(self):
        for short_by in (1, 10**6):
            with self.subTest(short_by=short_by):
                root = self.fresh_root()
                write_twin(root, short_by)
                results = evaluate_by_id(root)
                self.assertEqual(sorted(results), sorted(FIXTURE_LINES))
                for row_id, result in results.items():
                    with self.subTest(row_id, baseline=result.row.baseline):
                        if result.row.baseline > 0:
                            self.assertIn("below baseline", result.violation or "")
                        else:
                            self.assertIsNone(result.violation, result.violation)


class Case(NamedTuple):
    text: str
    rel: str | None = None


def module_path_not_counted(crate_src, crate_test_file, other_crate_file):
    call = MODULE_PATH_FROM_URI
    return (
        Case(rust_fn('    let p = ModulePath::single("test");')),
        Case(rust_fn('    let p = ModulePath::single( "x");')),
        Case(rust_fn("    // " + call)),
        Case(rust_fn('    let s = "ModulePath::single(name)";')),
        Case(cfg_test_module(call)),
        Case(rust_fn("    " + call), rel=crate_test_file),
        Case(rust_fn("    " + call), rel=crate_src + "test_fixtures.rs"),
        Case(rust_fn("    " + call), rel=other_crate_file),
    )


NOT_COUNTED = {
    "front-end-module-path-lsp": module_path_not_counted(
        LSP_SRC, LSP_SRC + "diagnostics/tests.rs", CLI_FILE),
    "front-end-module-path-cli": module_path_not_counted(
        CLI_SRC, CLI_SRC + "check_verdict/foo_tests.rs", LSP_FILE),
    "stdlib-root-literal": (
        Case(rust_fn("    // " + STDLIB_ROOT_JOIN)),
        Case(rust_fn("    /// " + STDLIB_ROOT_JOIN)),
        Case(rust_fn('    let f = root.join("crates/reify-compiler/stdlib/fea.ri");')),
        Case(rust_fn('    let d = root.join("crates/reify-compiler/stdlib/");')),
        Case(rust_fn('    let s = r#"root.join("crates/reify-compiler/stdlib")"#;')),
        Case(cfg_test_module(STDLIB_ROOT_JOIN)),
        Case(rust_fn("    " + STDLIB_ROOT_JOIN), rel="gui/src-tauri/src/tests/engine_tests.rs"),
        Case(rust_fn("    " + STDLIB_ROOT_JOIN), rel="crates/reify-test-support/src/lib.rs"),
    ),
    "stdlib-import-resolver": (
        Case(rust_fn("    // ModuleResolver::resolve_import_path calls .exists()")),
        Case("fn resolve_import_path(&self, p: &str) -> Option<PathBuf> {\n    None\n}\n"),
        Case(cfg_test_module(IMPORT_RESOLVE)),
        Case(rust_fn("    " + IMPORT_RESOLVE), rel=LSP_SRC + "references/rename/tests.rs"),
        Case(rust_fn("    " + IMPORT_RESOLVE), rel=CLI_FILE),
    ),
    "lsp-method-literal": (
        Case(rust_fn("    // " + HOVER_ARM)),
        # The raw line matches from the escaped quote, inside the literal.
        Case(rust_fn(r'    let s = "\"textDocument/hover";')),
        Case(rust_fn('    let s = r#"method: "textDocument/hover""#;')),
        Case(rust_fn('    let a = ("initializeParams", "shutdownRequested");')),
        Case(rust_fn('    let key = "exitCode";')),
        Case(cfg_test_module(HOVER_ARM)),
        Case(rust_fn("    " + HOVER_ARM), rel=LSP_METHOD_HOME),
        Case(rust_fn("    " + HOVER_ARM), rel="gui/src-tauri/src/tests/lsp_lane_routing_tests.rs"),
        Case(rust_fn("    " + HOVER_ARM), rel=LSP_SRC + "diagnostics/tests.rs"),
        Case(rust_fn("    " + HOVER_ARM), rel=CLI_FILE),
    ),
    "member-list-arm": (
        Case(rust_fn("        Declaration::Structure(s) => s.name.as_str(),")),
        Case(rust_fn("        Declaration::Structure(s) => &t.members,")),
        # A block arm: the engine matches one line at a time.
        Case(rust_fn("        Declaration::Structure(s) => {",
                     "            &s.members",
                     "        }")),
        Case(rust_fn("        CompiledDeclaration::Structure(s) => &s.members,")),
        Case(rust_fn("        Declaration::Structure(s) => &s.members_count,")),
        Case(rust_fn("        // " + STRUCTURE_MEMBERS_ARM)),
        Case(cfg_test_module(STRUCTURE_MEMBERS_ARM)),
        Case(rust_fn("    " + STRUCTURE_MEMBERS_ARM), rel=LSP_SRC + "references/local/tests.rs"),
        Case(rust_fn("    " + STRUCTURE_MEMBERS_ARM), rel="crates/reify-compiler/src/demo.rs"),
    ),
    "front-end-compile-entry-lsp": (
        Case(rust_fn("    // " + COMPILE_PROGRAM_CALL)),
        Case(rust_fn('    let s = "program::compile_program(entry, text)";')),
        Case("pub fn compile_program(entry: &Path) -> Program {\n    Program::new(entry)\n}\n"),
        Case(rust_fn("    let p = recompile_program(entry);")),
        Case("fn compile(parsed: &ParsedModule) -> CompiledModule {\n    todo()\n}\n"),
        Case("fn compile_with_prelude(p: &ParsedModule) -> CompiledModule {\n    todo()\n}\n"),
        Case(rust_fn("    let m = engine.compile(&parsed);")),
        Case(rust_fn("    let r = Regex::compile(pattern);")),
        Case(rust_fn("    let r = precompile(pattern);")),
        Case(cfg_test_module(COMPILE_PROGRAM_CALL)),
        Case(rust_fn("    " + COMPILE_PROGRAM_CALL), rel=LSP_SRC + "analysis/tests.rs"),
        Case(rust_fn("    " + COMPILE_PROGRAM_CALL), rel="crates/reify-compiler/src/demo.rs"),
    ),
}

MODULE_PATH_COUNTED = (
    (2, Case(rust_fn("    let (a, b) = (reify_core::ModulePath::single(stem), "
                     "ModulePath::single(name.as_str()));"))),
    (1, Case(rust_fn("    let p = ModulePath::single(",
                     "        stem.to_string(),",
                     "    );"))),
)

COUNTED = {
    "front-end-module-path-lsp": MODULE_PATH_COUNTED,
    "front-end-module-path-cli": MODULE_PATH_COUNTED,
    "stdlib-root-literal": (
        (2, Case(rust_fn('    let (a, b) = (Path::new("crates/reify-compiler/stdlib"), '
                         '"crates/reify-compiler/stdlib");'))),
        # The scope is every crate's src plus the GUI, not reify-lsp alone.
        (1, Case(rust_fn("    " + STDLIB_ROOT_JOIN), rel=GUI_FILE)),
        (1, Case(rust_fn("    " + STDLIB_ROOT_JOIN), rel="crates/reify-compiler/src/demo.rs")),
    ),
    "stdlib-import-resolver": (
        (1, Case(rust_fn("    let path = resolver",
                         "        .resolve_import_path(import_path)",
                         "        .ok()?;"))),
    ),
    "lsp-method-literal": (
        (4, Case(rust_fn('    let all = ["initialize", "initialized", "shutdown", '
                         '"textDocument/didOpen"];'))),
        (1, Case(rust_fn("    " + HOVER_ARM), rel="gui/src-tauri/src/lsp_bridge.rs")),
        (1, Case(rust_fn('    let is_document = method.starts_with("textDocument/");'))),
        (2, Case(rust_fn('    let (a, b) = ("textDocument/semanticTokens/full", "exit");'))),
    ),
    "member-list-arm": (
        (1, Case(rust_fn("        reify_ast::Declaration::Purpose(p) => "
                         "(&p.members, p.name.as_str()),"))),
        (1, Case(rust_fn("        Declaration::Trait(t) => Some(&t.members),"))),
        # Not tied to today's four kinds.
        (1, Case(rust_fn("        Declaration::Mixin(m) => &m.members,"))),
        # Two arms sharing one binding name still count as two.
        (2, Case(rust_fn("        Declaration::Structure(s) => &s.members, "
                         "Declaration::Purpose(s) => &s.members,"))),
    ),
    "front-end-compile-entry-lsp": (
        (2, Case(rust_fn("    let (a, b) = (program::compile_program(e, t, &r, c, &k), "
                         "program::compile_detached_entry(&p, c, &k));"))),
        (1, Case(rust_fn("    let compiled = program::compile_detached_entry(",
                         "        &parsed,",
                         "        cfg,",
                         "        &SimpleConstraintChecker,",
                         "    );"))),
        (1, Case(rust_fn("    let module = program::compile_single_file(&parsed, cfg);"))),
        (1, Case(rust_fn("    let module = reify_compiler::compile(&parsed);"))),
        (1, Case(rust_fn("    let module = compile_with_stdlib_checked(&parsed, &checker);"))),
        (1, Case(rust_fn("    let module = reify_compiler::compile_with_stdlib_with_config("
                         "&parsed, &config);"))),
        (1, Case(rust_fn("    let module = compile_with_prelude_context_checked("
                         "&parsed, &ctx, &checker);"))),
        (1, Case(rust_fn("    let dag = module_dag::compile_project_with_entry_source_cfg("
                         "entry, text, &resolver, cfg);"))),
        (1, Case(rust_fn("    dag.compile_module(\"parts\", &resolver)?;"))),
        (1, Case(rust_fn("    let unit = reify_compiler::compile_source_unit("
                         "&expr, &scope, &spec, &enums, &fns, &mut diags);"))),
        # Bare, after `use reify_compiler::compile`.
        (1, Case(rust_fn("    let module = compile(&parsed);"))),
    ),
}


class RowExclusions(TempRoot):

    def setUp(self):
        super().setUp()
        write_twin(self.root)

    def evaluate_case(self, row_id, case):
        with reverted_edit(self.root, case.rel or sample_file(row_id), case.text):
            return evaluate_row(self.root, row_id)

    def test_excluded_spellings_do_not_count(self):
        for row_id, cases in NOT_COUNTED.items():
            for case in cases:
                with self.subTest(row_id, text=case.text, rel=case.rel):
                    result = self.evaluate_case(row_id, case)
                    self.assertEqual(result.count, result.row.baseline)
                    self.assertIsNone(result.violation, result.violation)

    def test_counted_spellings_count_every_occurrence(self):
        for row_id, cases in COUNTED.items():
            for added, case in cases:
                with self.subTest(row_id, text=case.text, rel=case.rel):
                    result = self.evaluate_case(row_id, case)
                    self.assertEqual(result.count, result.row.baseline + added)


class LiveTree(unittest.TestCase):

    def test_every_row_sits_exactly_at_its_baseline(self):
        for result in rcr.evaluate(rows(REPO_ROOT), REPO_ROOT):
            print(result.summary)
            with self.subTest(result.row.row_id):
                self.assertIsNone(result.violation, result.violation)


if __name__ == "__main__":
    unittest.main()
