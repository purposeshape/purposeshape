#!/usr/bin/env python3
"""Contract tests for the construct-ratchet engine
tests/infra/rust_construct_ratchet.py, over hermetic temp-root fixtures.

The discovered member is the wrapper tests/infra/test_rust_construct_ratchet.sh.
Suites that pin real rows (e.g. tests/infra/test_compiler_decl_pass_ratchets.py)
build on this engine; its contract lives here so it outlives any one of them.
"""

import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import contextmanager
from pathlib import Path
from unittest import mock

INFRA_DIR = Path(__file__).resolve().parent

sys.path.insert(0, str(INFRA_DIR))

import rust_construct_ratchet as rcr  # noqa: E402
from rust_construct_ratchet_fixtures import (  # noqa: E402
    TempRoot, appended_sample, cfg_test_module, reverted_edit, rust_fn)


def demo_row(construct, *paths, view=rcr.View.CODE, baseline=10, target=0,
             row_id="demo", lowered_by="owner-x", cut_items=()):
    return rcr.Row(row_id=row_id, construct=re.compile(construct), view=view,
                   paths=paths, baseline=baseline, target=target,
                   lowered_by=lowered_by, cut_items=cut_items)


def write_shim(directory, command, body):
    """An executable /bin/sh script named `command` in `directory`."""
    shim = Path(directory) / command
    shim.write_text(f"#!/bin/sh\n{body}\n")
    shim.chmod(0o755)


@contextmanager
def counted_runs(*commands):
    """Put a shim for each command first on PATH that logs one line per run,
    then execs the real binary resolved before PATH is patched. Yields a
    function from a command name to its run count so far."""
    with tempfile.TemporaryDirectory() as shim_dir:
        logs = {}
        for command in commands:
            real = shutil.which(command)
            log = Path(shim_dir) / f"{command}.log"
            log.touch()
            write_shim(shim_dir, command, f"echo run >> {shlex.quote(str(log))}\n"
                                          f'exec {shlex.quote(real)} "$@"')
            logs[command] = log
        path = f"{shim_dir}{os.pathsep}{os.environ.get('PATH', '')}"
        with mock.patch.dict(os.environ, {"PATH": path}):
            yield lambda command: len(logs[command].read_text().splitlines())


class Views(TempRoot):

    def assert_starts_in_code_hits(self, expected_hits):
        for construct, hits in expected_hits.items():
            with self.subTest(construct):
                result = self.evaluate_one(
                    demo_row(construct, "src/a.rs", view=rcr.View.STARTS_IN_CODE))
                self.assertEqual(result.hits, hits)

    def test_code_view_counts_code_occurrences_only(self):
        self.write("src/a.rs", rust_fn(
            "    needle(1);",
            "    // needle(2)",
            "    /// needle(3)",
            '    let s = "needle(4)";',
            "    /* needle(5) */",
            "    needle(6); needle(7);",
        ) + cfg_test_module("needle(8);"))
        result = self.evaluate_one(demo_row(r"\bneedle\(", "src/a.rs"))
        self.assertEqual(result.count, 3)
        self.assertEqual(result.hits, ("src/a.rs:2", "src/a.rs:7", "src/a.rs:7"))

    def test_code_view_counts_text_only_the_lexed_line_spells(self):
        self.write("src/a.rs", rust_fn('    let s = "abc";'))
        blanked = self.evaluate_one(demo_row(r'= "";', "src/a.rs", baseline=1))
        self.assertEqual(blanked.hits, ("src/a.rs:2",))

    def test_starts_in_code_view_anchors_at_each_raw_line_start(self):
        self.write("src/a.rs", rust_fn('    "needle_a".len();'))
        result = self.evaluate_one(
            demo_row(r'^\s*"needle_', "src/a.rs", view=rcr.View.STARTS_IN_CODE))
        self.assertEqual(result.hits, ("src/a.rs:2",))

    def test_starts_in_code_view_counts_literal_openers_only(self):
        self.write("src/a.rs", rust_fn(
            '    let a = "needle_x";',
            '    let b = r#"needle_y"#;',
            '    foo(); // "needle_z"',
            '    /// "needle_w"',
            "    let c = needle_v;",
            '    foo(); /* "needle_u" */',
            "    /* opened",
            '    "needle_s" */ bar();',
            '    let r = r#"first',
            '    "needle_r" second"#;',
            r'    let e = "\"needle_q\"";',
            '    /* x */ let f = "needle_p";',
            '    let g = "multi',
            '    line"; let h = "needle_o";',
        ) + cfg_test_module('let d = "needle_t";'))
        result = self.evaluate_one(
            demo_row('"needle_', "src/a.rs", view=rcr.View.STARTS_IN_CODE))
        self.assertEqual(result.hits,
                         ("src/a.rs:2", "src/a.rs:3", "src/a.rs:13", "src/a.rs:15"))

    def test_starts_in_code_view_counts_char_literal_openers_only(self):
        self.write("src/a.rs", rust_fn(
            "    let c = 'x';",
            "    let q = '\"';",
            "    let b = b'y';",
            "    let s: &'static str = \"\";",
        ))
        expected_hits = {
            "x'": (), "\"'": (), "y'": (), "';": (),
            "'x'": ("src/a.rs:2",), "'static": ("src/a.rs:5",),
        }
        self.assert_starts_in_code_hits(expected_hits)

    def test_starts_in_code_view_counts_a_prefixed_literal_opener_whatever_its_content(self):
        self.write("src/a.rs", rust_fn(
            '    let a = r#"needle_n "q" "#;',
            r'    let b = r"needle_m\";',
            '    let c = br#"needle_l"q"#;',
            '    let d = cr#"needle_k"q"#;',
            '    let e = r##"needle_j "# x"##;',
            '    let f = r#"x r"needle_i"#;',
            '    let g = r#"needle_h "q"',
            '    "#;',
            '    /* r#"needle_g "q"# */',
            '    foo(); // r#"needle_f "q"#',
            '    let h = r#"needle_e"#; let i = r#"needle_d "q" "#;',
            '    let j = r##"x r#"needle_c"##;',
        ))
        expected_hits = {
            '"needle_': ("src/a.rs:2", "src/a.rs:3", "src/a.rs:4", "src/a.rs:5", "src/a.rs:6",
                         "src/a.rs:8", "src/a.rs:12", "src/a.rs:12"),
            '#"needle_': ("src/a.rs:2", "src/a.rs:4", "src/a.rs:5", "src/a.rs:6",
                          "src/a.rs:8", "src/a.rs:12", "src/a.rs:12"),
        }
        self.assert_starts_in_code_hits(expected_hits)

    def test_starts_in_code_view_counts_an_opener_that_abuts_a_raw_literals_closing_hashes(self):
        self.write("src/a.rs", rust_fn(
            '    f(r#"a"#"needle_b");',
            '    f(r#"a"##"needle_a");',
        ))
        expected_hits = {
            '"needle_': ("src/a.rs:2", "src/a.rs:3"),
            '#"needle_': ("src/a.rs:3",),
        }
        self.assert_starts_in_code_hits(expected_hits)

    def test_starts_in_code_view_counts_each_opener_on_a_line(self):
        self.write("src/a.rs", rust_fn('    f("needle_a", "needle_b"); // "needle_c"'))
        result = self.evaluate_one(
            demo_row('"needle_', "src/a.rs", view=rcr.View.STARTS_IN_CODE))
        self.assertEqual(result.hits, ("src/a.rs:2", "src/a.rs:2"))


DECL_HEADER = re.compile(r"\bDecl = Decl \{")

MULTI_LINE_ITEM = (rust_fn('    f("needle_a");')
                   + "const D: Decl = Decl {\n"
                   + '    names: &["needle_b"],\n'
                   + '    nested: &[Inner { name: "needle_c", note: "a { brace" }],\n'
                   + "    deep: Inner {\n"
                   + '        name: "needle_d",\n'
                   + "    },\n"
                   + "};\n"
                   + rust_fn('    f("needle_e");'))


class CutItems(TempRoot):

    def needle_hits(self, cut_items):
        return self.evaluate_one(demo_row('"needle_', "src/a.rs", view=rcr.View.STARTS_IN_CODE,
                                          cut_items=cut_items)).hits

    def test_a_multi_line_items_body_is_cut_in_both_views_through_its_closing_line(self):
        self.write("src/a.rs", MULTI_LINE_ITEM)
        self.assertEqual(self.needle_hits((DECL_HEADER,)), ("src/a.rs:2", "src/a.rs:12"))
        self.assertEqual(self.needle_hits(()), ("src/a.rs:2", "src/a.rs:5", "src/a.rs:6",
                                                "src/a.rs:8", "src/a.rs:12"))
        cut = self.evaluate_one(demo_row(r"\bInner\b", "src/a.rs", cut_items=(DECL_HEADER,)))
        self.assertEqual(cut.hits, ())
        uncut = self.evaluate_one(demo_row(r"\bInner\b", "src/a.rs"))
        self.assertEqual(uncut.hits, ("src/a.rs:6", "src/a.rs:7"))

    def test_a_one_line_item_cuts_only_its_own_line(self):
        self.write("src/a.rs", 'const E: Decl = Decl { names: &["needle_f"] };\n'
                               + rust_fn('    f("needle_g");'))
        self.assertEqual(self.needle_hits((DECL_HEADER,)), ("src/a.rs:3",))

    def test_code_after_an_items_close_on_its_line_extends_no_cut(self):
        self.write("src/a.rs", "const D: Decl = Decl {\n"
                               + '    names: &["needle_b"],\n'
                               + "}; fn g() {\n"
                               + '    f("needle_x");\n'
                               + "}\n"
                               + 'const E: Decl = Decl { names: &["needle_y"] }; fn h() {\n'
                               + '    f("needle_z");\n'
                               + "}\n"
                               + "const F: Decl = Decl { names: &[] }; const G: Decl = Decl {\n"
                               + '    names: &["needle_w"],\n'
                               + "};\n")
        self.assertEqual(self.needle_hits((DECL_HEADER,)), ("src/a.rs:4", "src/a.rs:7"))

    def test_a_header_whose_braces_do_not_open_on_its_line_cuts_only_that_line(self):
        self.write("src/a.rs", 'const D: Decl = make("needle_a")\n'
                               + "    .with(Decl {\n"
                               + '        names: &["needle_b"],\n'
                               + "    });\n"
                               + "fn g() { let D: Decl = make() } fn h() {\n"
                               + '    f("needle_c");\n'
                               + "}\n")
        self.assertEqual(self.needle_hits((re.compile(r"\bD: Decl ="),)),
                         ("src/a.rs:3", "src/a.rs:6"))

    def test_each_header_opens_its_own_item_and_a_line_walks_from_its_earliest_match(self):
        self.write("src/a.rs", "const A: Outer = Outer {\n"
                               + '    names: &["needle_a"],\n'
                               + "};\n"
                               + rust_fn('    f("needle_b");')
                               + "const B: Inner = Inner {\n"
                               + '    names: &["needle_c"],\n'
                               + "};\n"
                               + 'const C: Outer = Outer { inner: Inner { names: &["needle_d"] },\n'
                               + '    names: &["needle_e"],\n'
                               + "};\n")
        outer, inner = re.compile(r"\bOuter \{"), re.compile(r"\bInner \{")
        self.assertEqual(self.needle_hits((outer, inner)), ("src/a.rs:5",))
        self.assertEqual(self.needle_hits((inner, outer)), ("src/a.rs:5",))
        self.assertEqual(self.needle_hits((inner,)), ("src/a.rs:2", "src/a.rs:5", "src/a.rs:11"))

    def test_a_header_that_is_not_production_code_opens_no_cut(self):
        self.write("src/a.rs", rust_fn("    // const D: Decl = Decl {", '    f("needle_h");')
                   + rust_fn('    let s = "const D: Decl = Decl {";', '    f("needle_i");'))
        self.assertEqual(self.needle_hits((DECL_HEADER,)), ("src/a.rs:3", "src/a.rs:7"))

    def test_the_cut_is_per_row_and_adds_no_lexer_run(self):
        self.write("src/a.rs", MULTI_LINE_ITEM)
        rows = (demo_row('"needle_', "src/a.rs", view=rcr.View.STARTS_IN_CODE,
                         row_id="cut", cut_items=(DECL_HEADER,)),
                demo_row('"needle_', "src/a.rs", view=rcr.View.STARTS_IN_CODE, row_id="uncut"))
        with counted_runs("awk") as runs:
            results = rcr.evaluate(rows, self.root)
            self.assertLessEqual(runs("awk"), 2)
        self.assertEqual({result.row.row_id: result.hits for result in results}, {
            "cut": ("src/a.rs:2", "src/a.rs:12"),
            "uncut": ("src/a.rs:2", "src/a.rs:5", "src/a.rs:6", "src/a.rs:8", "src/a.rs:12"),
        })


class Scope(TempRoot):

    def test_glob_recurses_and_sums_across_files(self):
        self.write("crates/one/src/lib.rs", rust_fn("    needle();"))
        self.write("crates/two/src/deep/mod.rs", rust_fn("    needle();", "    needle();"))
        self.write("crates/one/tests/t.rs", rust_fn("    needle();"))
        result = self.evaluate_one(demo_row(r"\bneedle\(", "crates/*/src/**/*.rs"))
        self.assertEqual(result.count, 3)
        self.assertEqual(result.files,
                         ("crates/one/src/lib.rs", "crates/two/src/deep/mod.rs"))

    def test_glob_matching_no_file_is_a_violation(self):
        self.write("src/a.rs", rust_fn("    needle();"))
        result = self.evaluate_one(
            demo_row(r"\bneedle\(", "src/a.rs", "gone/*.rs", row_id="stale-row"))
        self.assertEqual(result.missing_paths, ("gone/*.rs",))
        self.assertIsNotNone(result.violation)
        self.assertIn("stale-row", result.violation)
        self.assertIn("gone/*.rs", result.violation)

    def test_file_matched_by_two_globs_counts_once(self):
        self.write("src/a.rs", rust_fn("    needle();"))
        result = self.evaluate_one(demo_row(r"\bneedle\(", "src/a.rs", "src/*.rs"))
        self.assertEqual(result.count, 1)
        self.assertEqual(result.files, ("src/a.rs",))

    def test_relative_root_reads_a_file_named_like_an_awk_assignment(self):
        self.write("k=v.rs", rust_fn("    needle();"))
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(self.root)
        (result,) = rcr.evaluate((demo_row(r"\bneedle\(", "k=v.rs", baseline=1),), Path("."))
        self.assertEqual(result.hits, ("k=v.rs:2",))


class ScanSet(TempRoot):

    def write_all(self, *rels):
        for rel in rels:
            self.write(rel, rust_fn())

    def test_returns_the_sorted_repo_relative_files_the_globs_match_and_no_directory(self):
        self.write_all("crates/b/src/lib.rs", "crates/a/src/m/mod.rs", "crates/a/src/lib.rs")
        self.assertEqual(rcr.scan_set(self.root, ("crates/*/src/*",)),
                         ("crates/a/src/lib.rs", "crates/b/src/lib.rs"))

    def test_a_file_two_globs_match_appears_once(self):
        self.write_all("crates/a/src/lib.rs")
        self.assertEqual(rcr.scan_set(self.root, ("crates/a/src/*.rs", "crates/*/src/**/*.rs")),
                         ("crates/a/src/lib.rs",))

    def test_a_file_entry_drops_only_the_path_equal_to_it(self):
        kept = ("crates/a/src/x.rs.bak", "crates/a/src/xy.rs")
        self.write_all("crates/a/src/x.rs", *kept)
        self.assertEqual(rcr.scan_set(self.root, ("crates/a/src/*",), ("crates/a/src/x.rs",)),
                         kept)
        self.assertTrue(rcr.is_excluded("crates/a/src/x.rs", ("crates/a/src/x.rs",)))
        self.assertFalse(rcr.is_excluded("crates/a/src/xy.rs", ("crates/a/src/x.rs",)))

    def test_a_directory_entry_drops_every_path_under_it(self):
        kept = ("crates/a/src/lib.rs", "crates/a/src/m.rs")
        self.write_all("crates/a/src/m/mod.rs", "crates/a/src/m/deep/x.rs", *kept)
        self.assertEqual(rcr.scan_set(self.root, ("crates/a/src/**/*.rs",), ("crates/a/src/m/",)),
                         kept)
        self.assertTrue(rcr.is_excluded("crates/a/src/m/deep/x.rs", ("crates/a/src/m/",)))

    def test_a_name_pattern_drops_a_path_whose_file_name_matches_it(self):
        kept = ("crates/a/src/lib.rs", "crates/a/src/tests_helper.rs")
        self.write_all("crates/a/src/m/tests.rs", "crates/a/src/foo_tests.rs", *kept)
        self.assertEqual(rcr.scan_set(self.root, ("crates/a/src/**/*.rs",),
                                      excluded_names=("*tests.rs",)),
                         kept)
        self.assertTrue(rcr.is_excluded("crates/a/src/foo_tests.rs", (), ("*tests.rs",)))
        self.assertFalse(rcr.is_excluded("crates/a/src/tests_helper.rs", (), ("*tests.rs",)))

    def test_an_excluded_entry_naming_no_file_is_harmless(self):
        self.write_all("crates/a/src/lib.rs")
        self.assertEqual(rcr.scan_set(self.root, ("crates/a/src/*.rs",),
                                      ("crates/a/src/gone.rs", "crates/gone/")),
                         ("crates/a/src/lib.rs",))


class Baseline(TempRoot):

    def setUp(self):
        super().setUp()
        self.write("src/a.rs", rust_fn("    needle();", "    quiet();", "    needle();"))

    def result_at(self, baseline):
        return self.evaluate_one(
            demo_row(r"\bneedle\(", "src/a.rs", baseline=baseline, target=0,
                     row_id="ratchet-row", lowered_by="owner-x"))

    def test_count_at_baseline_is_clean(self):
        result = self.result_at(2)
        self.assertEqual(result.count, 2)
        self.assertIsNone(result.violation)

    def test_count_below_baseline_is_stale_naming_row_owner_and_new_count(self):
        violation = self.result_at(5).violation
        self.assertIsNotNone(violation)
        for fragment in ("ratchet-row", "owner-x", "2 occurrence(s)", "below baseline 5"):
            self.assertIn(fragment, violation)

    def test_count_above_baseline_names_row_owner_target_and_hits(self):
        violation = self.result_at(1).violation
        self.assertIsNotNone(violation)
        for fragment in ("ratchet-row", "2 occurrence(s)", "baseline 1", "target 0",
                         "owner-x", "src/a.rs:2", "src/a.rs:4"):
            self.assertIn(fragment, violation)
        self.assertNotIn("below baseline", violation)

    def test_summary_reports_count_over_baseline_and_owner(self):
        summary = self.evaluate_one(
            demo_row(r"\bneedle\(", "src/a.rs", baseline=3, target=0)).summary
        for fragment in ("demo", "2/3", "owner-x"):
            self.assertIn(fragment, summary)


class LexFailure(TempRoot):

    def test_unbalanced_file_raises_lex_error_naming_the_file(self):
        self.write("src/broken.rs", "fn open() {\n    needle(1);\n")
        with self.assertRaises(rcr.LexError) as caught:
            rcr.evaluate((demo_row(r"\bneedle\(", "src/broken.rs"),), self.root)
        self.assertIn("src/broken.rs", str(caught.exception))

    def test_unlaunchable_lexer_raises_lex_error_naming_the_file(self):
        self.write("src/a.rs", rust_fn("    needle();"))
        with mock.patch.dict(os.environ, {"PATH": str(self.fresh_root())}):
            with self.assertRaises(rcr.LexError) as caught:
                rcr.evaluate((demo_row(r"\bneedle\(", "src/a.rs"),), self.root)
        self.assertIn("src/a.rs", str(caught.exception))

    def test_unbalanced_file_in_a_batch_names_that_file(self):
        self.write("src/a.rs", rust_fn("    needle();"))
        self.write("src/b.rs", "fn open() {\n    needle(1);\n")
        with self.assertRaises(rcr.LexError) as caught:
            rcr.evaluate((demo_row(r"\bneedle\(", "src/*.rs"),), self.root)
        self.assertIn("src/b.rs", str(caught.exception))
        self.assertNotIn("src/a.rs", str(caught.exception))

    def test_a_failure_with_no_diagnostic_names_the_batch(self):
        for name in ("a", "b"):
            self.write(f"src/{name}.rs", rust_fn("    needle();"))
        shim_dir = self.fresh_root()
        write_shim(shim_dir, "awk", "exit 2")
        with mock.patch.dict(os.environ, {"PATH": f"{shim_dir}{os.pathsep}{os.environ['PATH']}"}):
            with self.assertRaises(rcr.LexError) as caught:
                rcr.evaluate((demo_row(r"\bneedle\(", "src/*.rs"),), self.root)
        self.assertIn(f"2 files under {self.root / 'src'}", str(caught.exception))


EVALUATE_COLD_THEN_RETRY = r'''
import json, os, re, sys
from pathlib import Path
infra_dir, root, failing_path = sys.argv[1:]
sys.path.insert(0, infra_dir)
import rust_construct_ratchet as rcr
rows = (rcr.Row(row_id="demo", construct=re.compile(r"\bneedle\("), view=rcr.View.CODE,
                paths=("src/a.rs",), baseline=10, target=0, lowered_by="owner-x"),)
report = {}
inherited_path = os.environ["PATH"]
os.environ["PATH"] = failing_path
try:
    rcr.evaluate(rows, Path(root))
except rcr.LexError as error:
    report["cold_error"] = str(error)
os.environ["PATH"] = inherited_path
report["retry_count"] = rcr.evaluate(rows, Path(root))[0].count
print(json.dumps(report))
'''


class ColdLexerLoad(TempRoot):
    """Each case runs in a fresh interpreter, where the lexer is not yet loaded."""

    def test_a_failed_load_names_the_file_and_the_next_evaluation_retries(self):
        self.write("src/a.rs", rust_fn("    needle();"))
        bash_shims = {"bash is not on PATH": None,
                      "bash exits non-zero": "echo no lib here >&2; exit 3",
                      "bash writes stderr": "echo warning >&2; printf '%s\\0%s' lexer view",
                      "an export is missing": "printf '%s' lexer",
                      "an export is empty": "printf '%s\\0%s' lexer ''"}
        for case, body in bash_shims.items():
            with self.subTest(case):
                failing_path = self.fresh_root()
                if body is not None:
                    write_shim(failing_path, "bash", body)
                proc = subprocess.run(
                    [sys.executable, "-c", EVALUATE_COLD_THEN_RETRY,
                     str(INFRA_DIR), str(self.root), str(failing_path)],
                    stdin=subprocess.DEVNULL, capture_output=True, text=True)
                self.assertEqual(proc.returncode, 0, proc.stderr)
                report = json.loads(proc.stdout)
                self.assertIn("src/a.rs", report.get("cold_error", ""), report)
                self.assertEqual(report["retry_count"], 1)


class LexerRuns(TempRoot):

    def test_one_evaluation_lexes_every_file_in_one_production_pass_and_one_probe_pass(self):
        self.write("src/a.rs", rust_fn("    needle();", '    let s = "alpha_x";'))
        self.write("src/b.rs", rust_fn('    let t = "alpha_y";', '    let u = "beta_z";'))
        self.write("src/c.rs", rust_fn('    let v = "beta_w";'))
        rows = (demo_row(r"\bneedle\(", "src/*.rs", row_id="code"),
                demo_row('"alpha_', "src/*.rs", view=rcr.View.STARTS_IN_CODE, row_id="alpha"),
                demo_row('"beta_', "src/*.rs", view=rcr.View.STARTS_IN_CODE, row_id="beta"))
        with counted_runs("awk") as runs:
            results = rcr.evaluate(rows, self.root)
            self.assertEqual(runs("awk"), 2)
        self.assertEqual({result.row.row_id: result.hits for result in results}, {
            "code": ("src/a.rs:2",),
            "alpha": ("src/a.rs:3", "src/b.rs:2"),
            "beta": ("src/b.rs:3", "src/c.rs:2"),
        })

    def test_code_rows_alone_lex_in_one_pass(self):
        for name in ("a", "b", "c"):
            self.write(f"src/{name}.rs", rust_fn("    needle();", "    other();"))
        rows = (demo_row(r"\bneedle\(", "src/*.rs", row_id="needle"),
                demo_row(r"\bother\(", "src/*.rs", row_id="other"))
        with counted_runs("awk") as runs:
            results = rcr.evaluate(rows, self.root)
            self.assertEqual(runs("awk"), 1)
        self.assertEqual([result.count for result in results], [3, 3])

    def test_files_no_row_needs_lexed_start_no_lexer(self):
        for name in ("a", "b"):
            self.write(f"src/{name}.rs", rust_fn("    other();"))
        rows = (demo_row('"alpha_', "src/*.rs", view=rcr.View.STARTS_IN_CODE, row_id="alpha"),
                demo_row('"beta_', "src/*.rs", view=rcr.View.STARTS_IN_CODE, row_id="beta"))
        with counted_runs("awk") as runs:
            results = rcr.evaluate(rows, self.root)
            self.assertEqual(runs("awk"), 0)
        self.assertEqual([result.count for result in results], [0, 0])

    def test_consecutive_evaluations_source_the_lexer_lib_at_most_once(self):
        self.write("src/a.rs", rust_fn("    needle();", '    let s = "alpha_x";'))
        rows = (demo_row(r"\bneedle\(", "src/*.rs", row_id="code"),
                demo_row('"alpha_', "src/*.rs", view=rcr.View.STARTS_IN_CODE, row_id="alpha"))
        with counted_runs("bash", "awk") as runs:
            rcr.evaluate(rows, self.root)
            rcr.evaluate(rows, self.root)
            self.assertLessEqual(runs("bash"), 1)
            self.assertGreater(runs("awk"), 0)

    def test_a_dangling_test_gate_does_not_hide_the_next_files_code(self):
        self.write("src/a.rs", rust_fn("    other();") + "#[cfg(test)]\n")
        self.write("src/b.rs", "mod helpers {\n    fn f() {\n        needle();\n    }\n}\n")
        result = self.evaluate_one(demo_row(r"\bneedle\(", "src/*.rs"))
        self.assertEqual(result.hits, ("src/b.rs:3",))


class RevertedEdit(TempRoot):

    def test_an_append_is_visible_inside_the_block_and_undone_after_it(self):
        before = self.write("src/a.rs", rust_fn("    a();")).read_bytes()
        with reverted_edit(self.root, "src/a.rs", "extra();\n") as path:
            self.assertEqual(path, self.root / "src/a.rs")
            self.assertEqual(path.read_bytes(), before + b"extra();\n")
        self.assertEqual((self.root / "src/a.rs").read_bytes(), before)

    def test_a_created_file_and_every_directory_it_needed_are_removed_after_the_block(self):
        self.write("src/a.rs", rust_fn())
        with reverted_edit(self.root, "src/new/deeper/b.rs", "fn b() {}\n") as path:
            self.assertEqual(path.read_text(encoding="utf-8"), "fn b() {}\n")
        self.assertFalse((self.root / "src/new").exists())
        self.assertEqual(sorted(p.relative_to(self.root).as_posix()
                                for p in self.root.rglob("*")), ["src", "src/a.rs"])

    def test_both_restorations_happen_when_the_block_raises(self):
        before = self.write("src/a.rs", rust_fn("    a();")).read_bytes()
        for rel in ("src/a.rs", "src/new/deeper/b.rs"):
            with self.subTest(rel):
                with self.assertRaises(RuntimeError):
                    with reverted_edit(self.root, rel, "extra();\n"):
                        raise RuntimeError("the case failed")
        self.assertEqual((self.root / "src/a.rs").read_bytes(), before)
        self.assertFalse((self.root / "src/new").exists())


class AppendedSample(TempRoot):

    def test_the_sample_is_appended_in_a_fn_and_the_location_names_its_line(self):
        before = self.write("src/a.rs", rust_fn("    a();", "    b();")).read_bytes()
        line = "    needle();"
        with appended_sample(self.root, "src/a.rs", line) as location:
            path = self.root / "src/a.rs"
            self.assertEqual(path.read_bytes(), before + rust_fn(line).encode())
            rel, number = location.rsplit(":", 1)
            self.assertEqual(rel, "src/a.rs")
            self.assertEqual(path.read_text(encoding="utf-8").split("\n")[int(number) - 1], line)

    def test_the_file_is_restored_after_the_block(self):
        before = self.write("src/a.rs", rust_fn("    a();")).read_bytes()
        with appended_sample(self.root, "src/a.rs", "    needle();"):
            pass
        self.assertEqual((self.root / "src/a.rs").read_bytes(), before)


class RowIdentity(TempRoot):

    def test_duplicate_row_id_is_rejected_naming_it(self):
        self.write("src/a.rs", rust_fn("    needle();"))
        twins = (demo_row(r"\bneedle\(", "src/a.rs", row_id="twin"),
                 demo_row(r"\bother\(", "src/a.rs", row_id="twin"))
        with self.assertRaises(ValueError) as caught:
            rcr.evaluate(twins, self.root)
        self.assertIn("'twin'", str(caught.exception))


class RowInvariants(unittest.TestCase):

    def assert_rejected(self, offending, **overrides):
        with self.assertRaises(ValueError) as caught:
            demo_row(r"\bneedle\(", *overrides.pop("paths", ("src/a.rs",)),
                     row_id="bad-row", **overrides)
        message = str(caught.exception)
        self.assertIn("bad-row", message)
        self.assertIn(offending, message)

    def test_target_above_baseline(self):
        self.assert_rejected("7", baseline=3, target=7)

    def test_negative_target(self):
        self.assert_rejected("-4", baseline=3, target=-4)

    def test_empty_paths(self):
        self.assert_rejected("()", paths=())

    def test_absolute_path(self):
        self.assert_rejected("/etc/a.rs", paths=("src/a.rs", "/etc/a.rs"))

    def test_dot_dot_path(self):
        self.assert_rejected("src/../../a.rs", paths=("src/../../a.rs",))

    def test_empty_lowered_by(self):
        self.assert_rejected("lowered_by", lowered_by="")

    def test_a_cut_item_header_matching_the_empty_string(self):
        self.assert_rejected("x*", cut_items=(re.compile("x*"),))

    def test_empty_row_id(self):
        with self.assertRaises(ValueError) as caught:
            demo_row(r"\bneedle\(", "src/a.rs", row_id="")
        self.assertIn("row_id is empty", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
