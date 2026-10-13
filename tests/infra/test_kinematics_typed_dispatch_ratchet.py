#!/usr/bin/env python3
"""Kinematics typed-dispatch adoption ratchet: PRD
docs/prds/v0_6/kinematics-typed-kinds-and-mechanism-record.md §4 C10 (INV
candidate 5).

Run through the sibling wrapper test_kinematics_typed_dispatch_ratchet.sh,
which run_all.sh discovers. A leaf that changes a row's count sets that row's
baseline to the measured count in the same diff; run
`python3 tests/infra/test_kinematics_typed_dispatch_ratchet.py` to see the
counts.
"""

import re
import tempfile
import unittest
from pathlib import Path


class FixtureTree(unittest.TestCase):
    """A per-test temp dir standing in for the repo root."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.addCleanup(self._tmp.cleanup)

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path


class ScanRule(FixtureTree):
    """C10's scan rule, clause by clause, on hermetic trees."""

    def scanned(self, rel):
        source = scan_tree(self.root).file(rel)
        self.assertIsNotNone(source, rel)
        return source

    def test_a_cfg_test_module_is_not_production(self):
        self.write("crates/fixture/src/lib.rs",
                   'fn production() -> &\'static str {\n'
                   '    "path_b"\n'
                   '}\n'
                   '\n'
                   '#[cfg(test)]\n'
                   'mod tests {\n'
                   '    fn helper() -> &\'static str {\n'
                   '        "path_a"\n'
                   '    }\n'
                   '}\n')
        source = self.scanned("crates/fixture/src/lib.rs")
        self.assertEqual(source.literals(View.PRODUCTION), ((2, "path_b"),))
        self.assertEqual(source.literals(View.ALL), ((2, "path_b"), (8, "path_a")))

    def test_b_cfg_all_test_module_is_not_production(self):
        self.write("crates/fixture/src/lib.rs",
                   '#[cfg(all(test, feature = "x"))]\n'
                   'mod t {\n'
                   '    const K: &str = "path_a";\n'
                   '}\n')
        source = self.scanned("crates/fixture/src/lib.rs")
        self.assertEqual(source.literals(View.PRODUCTION), ())
        self.assertEqual(source.literals(View.ALL), ((3, "path_a"),))

    def test_c_file_level_cfg_test_use_keeps_the_file_production(self):
        self.write("crates/fixture/src/lib.rs",
                   '#[cfg(test)]\n'
                   'use std::fmt;\n'
                   '\n'
                   'fn production() -> &\'static str {\n'
                   '    "path_a"\n'
                   '}\n')
        source = self.scanned("crates/fixture/src/lib.rs")
        self.assertEqual(source.literals(View.PRODUCTION), ((5, "path_a"),))

    def test_d_comments_and_raw_strings_yield_no_literal(self):
        self.write("crates/fixture/src/lib.rs",
                   '// "path_a"\n'
                   'fn f() {\n'
                   '    x(); // "path_a"\n'
                   '    /* "path_a" */\n'
                   '    /*\n'
                   '       "path_a"\n'
                   '    */\n'
                   '    let r = r#" leading "path_a" trailing "#;\n'
                   '    let genuine = "path_a";\n'
                   '}\n')
        source = self.scanned("crates/fixture/src/lib.rs")
        self.assertEqual(source.literals(View.ALL), ((9, "path_a"),))
        self.assertEqual(source.literals(View.PRODUCTION), ((9, "path_a"),))

    def test_e_braces_in_literals_do_not_end_a_test_module(self):
        self.write("crates/fixture/src/lib.rs",
                   '#[cfg(test)]\n'
                   'mod tests {\n'
                   "    const C: char = '}';\n"
                   '    const S: &str = "}";\n'
                   '    const K: &str = "path_a";\n'
                   '}\n'
                   'fn production() -> &\'static str { "path_b" }\n')
        source = self.scanned("crates/fixture/src/lib.rs")
        self.assertEqual(source.literals(View.PRODUCTION), ((7, "path_b"),))

    def test_f_files_under_a_tests_directory_are_not_scanned(self):
        self.write("crates/fixture/src/lib.rs", 'fn f() {}\n')
        self.write("crates/fixture/src/tests/helpers.rs", 'const K: &str = "path_a";\n')
        self.write("gui/src-tauri/src/tests/x.rs", 'const K: &str = "path_a";\n')
        self.write("gui/src-tauri/src/engine.rs", 'const K: &str = "path_a";\n')
        tree = scan_tree(self.root)
        self.assertIsNone(tree.file("crates/fixture/src/tests/helpers.rs"))
        self.assertIsNone(tree.file("gui/src-tauri/src/tests/x.rs"))
        engine = tree.file("gui/src-tauri/src/engine.rs")
        self.assertIsNotNone(engine)
        self.assertEqual(engine.literals(View.PRODUCTION), ((1, "path_a"),))

    def test_g_out_of_line_test_modules_are_not_production(self):
        self.write("crates/fixture/src/lib.rs",
                   'mod prod;\n'
                   '#[cfg(test)]\n'
                   'mod kin_tests;\n'
                   '#[cfg(test)]\n'
                   '#[path = "elsewhere.rs"]\n'
                   'mod other;\n')
        seeded = 'const K: &str = "path_a";\n'
        for rel in ("crates/fixture/src/kin_tests.rs",
                    "crates/fixture/src/kin_tests/deep.rs",
                    "crates/fixture/src/elsewhere.rs",
                    "crates/fixture/src/prod.rs"):
            self.write(rel, seeded)
        tree = scan_tree(self.root)
        for rel in ("crates/fixture/src/kin_tests.rs",
                    "crates/fixture/src/kin_tests/deep.rs",
                    "crates/fixture/src/elsewhere.rs"):
            with self.subTest(rel=rel):
                source = tree.file(rel)
                self.assertEqual(source.literals(View.PRODUCTION), ())
                self.assertEqual(source.literals(View.ALL), ((1, "path_a"),))
        prod = tree.file("crates/fixture/src/prod.rs")
        self.assertEqual(prod.literals(View.PRODUCTION), ((1, "path_a"),))

    def test_h_multi_line_calls_are_joined(self):
        self.write("crates/fixture/src/lib.rs",
                   'fn f() {\n'
                   '    eval_builtin(\n'
                   '        "snapshot",\n'
                   '        &[]);\n'
                   '}\n')
        text = self.scanned("crates/fixture/src/lib.rs").text(View.PRODUCTION)
        self.assertEqual(len(re.findall(r'\beval_builtin\s*\(\s*""', text)), 1)

    def test_i_unterminated_string_fails_loud_naming_the_file(self):
        self.write("crates/fixture/src/lib.rs", 'fn f() {}\n')
        self.write("crates/fixture/src/broken.rs", 'const K: &str = "open;\n')
        with self.assertRaises(ScanError) as caught:
            scan_tree(self.root)
        self.assertIn("crates/fixture/src/broken.rs", str(caught.exception))

    def test_i_missing_lexer_lib_fails_loud(self):
        self.write("crates/fixture/src/lib.rs", 'fn f() {}\n')
        with self.assertRaises(ScanError):
            scan_tree(self.root, lexer_lib=self.root / "no-such-lexer.sh")

    def test_i_a_tree_with_no_rust_file_fails_loud(self):
        self.write("crates/fixture/README.md", "no rust here\n")
        with self.assertRaises(ScanError):
            scan_tree(self.root)


if __name__ == "__main__":
    unittest.main()
