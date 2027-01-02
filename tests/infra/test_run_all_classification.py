#!/usr/bin/env python3
"""
test_run_all_classification.py — the bucket pragma contract of
tests/infra/run-all-classification-lib.sh (task 9303, run-all-runner υ).

Each tests/infra member declares its run_all.sh bucket in its own header,
as a `# run-all-bucket: <bucket>` line in its first 20 lines. The lib owns
the grammar: classification_unclassified <dir> names every member without
exactly one valid pragma line, classification_bucket <bucket> <dir> lists the
members of one bucket, classification_member_bucket <file> prints one file's
bucket, and classification_stamp_bucket <bucket> <file> is the one writer of
the line. Membership stays file-name based:
classification_discovered_set never consults a pragma.

Every case goes through run_all_lib_probe.run_lib: a fresh strict bash that
sources only the lib, in an environment holding no RUN_ALL_* or
REIFY_RUN_ALL_* variable unless the case passes one. Each case builds its own
tempdir INFRA dir.

The only time bound is the probe's hang guard.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_all_classification.sh.
"""

import os
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from run_all_lib_probe import run_lib  # noqa: E402  (imported after sys.path manipulation)
import run_all_fixture  # noqa: E402

LIB = INFRA_DIR / "run-all-classification-lib.sh"
BUCKETS = ("pool", "intra-run-serial", "host-exclusive")
SHEBANG = "#!/usr/bin/env bash\n"
BODY = "set -euo pipefail\nexit 0\n"


def pragma(bucket):
    return f"# run-all-bucket: {bucket}\n"


class PragmaContract(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="reify-classification.")
        self.addCleanup(self._tmp.cleanup)
        self.base = Path(os.path.realpath(self._tmp.name))
        self.infra = self.base / "infra"
        self.infra.mkdir()

    def member(self, name, text):
        path = self.infra / name
        path.write_text(text)
        path.chmod(path.stat().st_mode | stat.S_IXUSR)
        return path

    def unclassified(self, infra=None):
        proc = run_lib(LIB, 'classification_unclassified "$1"', infra or self.infra)
        self.assertEqual(proc.returncode, 0, f"stdout={proc.stdout!r} stderr={proc.stderr!r}")
        rows = {}
        order = []
        for line in proc.stdout.splitlines():
            name, sep, reason = line.partition("\t")
            self.assertEqual(sep, "\t", f"row {line!r} is not <name>TAB<reason>")
            rows[name] = reason
            order.append(name)
        return rows, order

    def bucket(self, bucket, infra=None, **env):
        return run_lib(LIB, 'classification_bucket "$1" "$2"', bucket, infra or self.infra, **env)

    def discovered(self, infra=None):
        proc = run_lib(LIB, 'classification_discovered_set "$1"', infra or self.infra)
        self.assertEqual(proc.returncode, 0, f"stdout={proc.stdout!r} stderr={proc.stderr!r}")
        return proc.stdout.splitlines()

    # (1)
    def test_every_member_with_one_valid_pragma_is_classified(self):
        self.member("test_a.sh", SHEBANG + pragma("pool") + BODY)
        self.member("test_b.sh", SHEBANG + pragma("intra-run-serial") + BODY)
        self.member("test_c.sh", SHEBANG + pragma("host-exclusive") + BODY)
        # Trailing whitespace is trimmed; leading `#` spacing is lenient.
        self.member("test_d.sh", SHEBANG + "#run-all-bucket:   pool \t\n" + BODY)
        proc = run_lib(LIB, 'classification_unclassified "$1"', self.infra)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(proc.stdout, "")

    # (2)
    def test_a_member_with_no_pragma_is_named_with_its_reason(self):
        self.member("test_ok.sh", SHEBANG + pragma("pool") + BODY)
        self.member("test_none.sh", SHEBANG + BODY)
        rows, _ = self.unclassified()
        self.assertEqual(set(rows), {"test_none.sh"})
        reason = rows["test_none.sh"]
        self.assertIn("run-all-bucket:", reason)
        self.assertIn("20", reason)

    # (3)
    def test_an_unknown_bucket_token_is_named_with_the_valid_buckets(self):
        self.member("test_typo.sh", SHEBANG + pragma("poool") + BODY)
        rows, _ = self.unclassified()
        self.assertEqual(set(rows), {"test_typo.sh"})
        reason = rows["test_typo.sh"]
        self.assertIn("poool", reason)
        for b in BUCKETS:
            self.assertIn(b, reason)

    # (4)
    def test_two_pragma_lines_are_refused_even_when_identical(self):
        self.member("test_two.sh", SHEBANG + pragma("pool") + pragma("pool") + BODY)
        self.member("test_mixed.sh", SHEBANG + pragma("pool") + pragma("host-exclusive") + BODY)
        rows, _ = self.unclassified()
        self.assertEqual(set(rows), {"test_two.sh", "test_mixed.sh"})
        for name in rows:
            self.assertIn("exactly one", rows[name])

    # (5)
    def test_the_window_is_the_first_20_lines(self):
        filler = "".join(f"# filler {i}\n" for i in range(2, 20))  # lines 2..19
        self.member("test_line20.sh", SHEBANG + filler + pragma("pool") + BODY)
        self.member("test_line21.sh", SHEBANG + filler + "# filler 20\n" + pragma("pool") + BODY)
        lines20 = (self.infra / "test_line20.sh").read_text().splitlines()
        lines21 = (self.infra / "test_line21.sh").read_text().splitlines()
        self.assertEqual(lines20[19], pragma("pool").rstrip("\n"))
        self.assertEqual(lines21[20], pragma("pool").rstrip("\n"))
        rows, _ = self.unclassified()
        self.assertEqual(set(rows), {"test_line21.sh"})
        self.assertIn("run-all-bucket:", rows["test_line21.sh"])

    # (6)
    def test_a_prose_mention_of_the_key_is_not_a_pragma_line(self):
        prose = "# the run-all-bucket: line sits on line 2 of every member\n"
        self.member("test_prose_only.sh", SHEBANG + prose + BODY)
        self.member("test_prose_and_pragma.sh", SHEBANG + pragma("pool") + prose + BODY)
        rows, _ = self.unclassified()
        self.assertEqual(set(rows), {"test_prose_only.sh"})

    # (7)
    def test_membership_never_depends_on_the_pragma(self):
        self.member("test_ok.sh", SHEBANG + pragma("pool") + BODY)
        self.member("test_none.sh", SHEBANG + BODY)
        self.member("test_typo.sh", SHEBANG + pragma("poool") + BODY)
        self.member("test_two.sh", SHEBANG + pragma("pool") + pragma("pool") + BODY)
        self.member("test_helpers.sh", SHEBANG + pragma("pool") + BODY)
        self.assertEqual(
            self.discovered(),
            ["test_none.sh", "test_ok.sh", "test_two.sh", "test_typo.sh"],
        )
        rows, order = self.unclassified()
        self.assertNotIn("test_helpers.sh", rows)
        self.assertEqual(order, ["test_none.sh", "test_two.sh", "test_typo.sh"])

    def test_the_remedy_is_one_line_naming_the_pragma_and_every_bucket(self):
        proc = run_lib(LIB, "classification_pragma_remedy")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        lines = proc.stdout.splitlines()
        self.assertEqual(len(lines), 1, proc.stdout)
        self.assertIn("# run-all-bucket:", lines[0])
        for b in BUCKETS:
            self.assertIn(b, lines[0])

    def test_unclassified_refuses_a_missing_dir(self):
        for args in ((), (self.base / "absent",), (self.infra / "file",)):
            (self.infra / "file").write_text("x\n")
            with self.subTest(args=args):
                proc = run_lib(LIB, 'classification_unclassified "$@"', *args)
                self.assertEqual(proc.returncode, 64, proc.stderr)
                self.assertEqual(proc.stdout, "")
                self.assertNotEqual(proc.stderr.strip(), "")

    # (8)
    def stamp(self, bucket, path):
        return run_lib(LIB, 'classification_stamp_bucket "$1" "$2"', bucket, path)

    def test_stamp_inserts_the_canonical_line_after_a_shebang(self):
        body = "# header comment\nset -euo pipefail\n\necho 'x'  \nexit 0\n"
        path = self.member("test_s.sh", SHEBANG + body)
        proc = self.stamp("intra-run-serial", path)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(path.read_bytes(), (SHEBANG + pragma("intra-run-serial") + body).encode())
        self.assertTrue(path.stat().st_mode & stat.S_IXUSR, "stamping dropped the executable bit")

    def test_stamp_inserts_the_canonical_line_first_without_a_shebang(self):
        body = "# no shebang\nexit 0\n"
        path = self.member("test_s.sh", body)
        proc = self.stamp("host-exclusive", path)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(path.read_bytes(), (pragma("host-exclusive") + body).encode())

    def test_stamp_refuses_an_invalid_bucket_writing_nothing(self):
        text = SHEBANG + BODY
        path = self.member("test_s.sh", text)
        proc = self.stamp("poool", path)
        self.assertEqual(proc.returncode, 64, proc.stderr)
        self.assertIn("poool", proc.stderr)
        self.assertEqual(path.read_text(), text)

    def test_stamp_refuses_a_file_that_already_has_a_pragma(self):
        for existing in (pragma("pool"), pragma("poool")):
            text = SHEBANG + existing + BODY
            path = self.member("test_s.sh", text)
            with self.subTest(existing=existing):
                proc = self.stamp("host-exclusive", path)
                self.assertEqual(proc.returncode, 1, proc.stderr)
                self.assertIn(str(path), proc.stderr)
                self.assertEqual(path.read_text(), text)

    def test_a_stamp_that_cannot_write_keeps_the_file_and_leaks_no_temp(self):
        if os.geteuid() == 0:
            self.skipTest("root writes a read-only file, so the write cannot be made to fail")
        text = SHEBANG + BODY
        path = self.member("test_s.sh", text)
        path.chmod(0o555)
        self.addCleanup(path.chmod, 0o755)
        tmpdir = self.base / "stamp-tmp"
        tmpdir.mkdir()
        proc = run_lib(LIB, 'classification_stamp_bucket "$1" "$2"', "pool", path, TMPDIR=str(tmpdir))
        self.assertNotEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(path.read_text(), text)
        self.assertEqual(sorted(p.name for p in tmpdir.iterdir()), [], "the stamp's temp file leaked")

    def test_stamped_members_are_classified(self):
        path = self.member("test_s.sh", SHEBANG + BODY)
        self.assertEqual(self.stamp("pool", path).returncode, 0)
        rows, _ = self.unclassified()
        self.assertEqual(rows, {})

    # step-3 (1)
    def test_bucket_lists_the_dirs_members_of_one_bucket_ignoring_any_manifest(self):
        self.member("test_p1.sh", SHEBANG + pragma("pool") + BODY)
        self.member("test_s1.sh", SHEBANG + pragma("intra-run-serial") + BODY)
        self.member("test_p2.sh", SHEBANG + pragma("pool") + BODY)
        self.member("test_h1.sh", SHEBANG + pragma("host-exclusive") + BODY)
        self.member("test_helpers.sh", SHEBANG + pragma("pool") + BODY)
        manifest = self.base / "decoy.manifest"
        manifest.write_text(
            "test_p1.sh host-exclusive\ntest_s1.sh pool\n"
            "test_p2.sh intra-run-serial\ntest_h1.sh pool\n"
        )
        expected = {
            "pool": ["test_p1.sh", "test_p2.sh"],
            "intra-run-serial": ["test_s1.sh"],
            "host-exclusive": ["test_h1.sh"],
        }
        for b, names in expected.items():
            with self.subTest(bucket=b):
                proc = self.bucket(b, RUN_ALL_CLASSIFICATION_MANIFEST=str(manifest))
                self.assertEqual(proc.returncode, 0, proc.stderr)
                self.assertEqual(proc.stdout.splitlines(), names)

    # step-3 (2)
    def test_an_unclassified_member_is_in_no_bucket_and_fails_the_call(self):
        self.member("test_ok.sh", SHEBANG + pragma("pool") + BODY)
        self.member("test_none.sh", SHEBANG + BODY)
        self.member("test_typo.sh", SHEBANG + pragma("poool") + BODY)
        self.member("test_two.sh", SHEBANG + pragma("pool") + pragma("pool") + BODY)
        for b in BUCKETS:
            with self.subTest(bucket=b):
                proc = self.bucket(b)
                self.assertEqual(proc.returncode, 1, proc.stderr)
                self.assertEqual(proc.stdout.splitlines(), ["test_ok.sh"] if b == "pool" else [])
                for bad in ("test_none.sh", "test_typo.sh", "test_two.sh"):
                    self.assertIn(bad, proc.stderr)

    # step-3 (3)
    def test_bucket_refuses_a_missing_dir_or_an_unknown_bucket(self):
        self.member("test_ok.sh", SHEBANG + pragma("pool") + BODY)
        cases = {
            "no dir": ("pool",),
            "absent dir": ("pool", self.base / "absent"),
            "file as dir": ("pool", self.infra / "test_ok.sh"),
            "unknown bucket": ("poool", self.infra),
        }
        for label, args in cases.items():
            with self.subTest(case=label):
                proc = run_lib(LIB, 'classification_bucket "$@"', *args)
                self.assertEqual(proc.returncode, 64, proc.stderr)
                self.assertEqual(proc.stdout, "")
                self.assertNotEqual(proc.stderr.strip(), "")
        proc = run_lib(LIB, 'classification_bucket "$@"', "poool", self.infra)
        self.assertIn("poool", proc.stderr)

    # step-3 (4)
    def test_the_real_host_exclusive_members_read_from_their_pragmas(self):
        proc = self.bucket("host-exclusive", INFRA_DIR)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        names = proc.stdout.splitlines()
        for name in ("test_cpu_load_governance.sh",
                     "test_cpu_load_governance_deflake.sh",
                     "test_warm_lane_pool.sh"):
            self.assertIn(name, names)

    def member_bucket(self, *args):
        return run_lib(LIB, 'classification_member_bucket "$@"', *args)

    def test_member_bucket_prints_the_one_valid_bucket_of_a_file(self):
        for b in BUCKETS:
            with self.subTest(bucket=b):
                path = self.infra / f"{b}.sh"  # any file, not a discovered member alone
                run_all_fixture.write_member(path, b, SHEBANG + BODY)
                proc = self.member_bucket(path)
                self.assertEqual((proc.returncode, proc.stdout), (0, b + "\n"), proc.stderr)

    def test_member_bucket_prints_nothing_for_a_file_without_a_pragma(self):
        proc = self.member_bucket(self.member("test_none.sh", SHEBANG + BODY))
        self.assertEqual((proc.returncode, proc.stdout, proc.stderr), (0, "", ""))

    def test_member_bucket_refuses_an_unknown_or_a_repeated_pragma(self):
        texts = {
            "unknown": SHEBANG + pragma("poool") + BODY,
            "duplicate": SHEBANG + pragma("pool") + pragma("pool") + BODY,
        }
        for label, text in texts.items():
            with self.subTest(pragma=label):
                name = f"test_{label}.sh"
                proc = self.member_bucket(self.member(name, text))
                self.assertEqual((proc.returncode, proc.stdout), (1, ""), proc.stderr)
                self.assertIn(name, proc.stderr)

    def test_member_bucket_refuses_a_path_that_is_no_regular_file(self):
        for args in ((), (self.base / "absent",), (self.infra,)):
            with self.subTest(args=args):
                proc = self.member_bucket(*args)
                self.assertEqual((proc.returncode, proc.stdout), (64, ""), proc.stderr)
                self.assertNotEqual(proc.stderr.strip(), "")

    # (9)
    def test_every_real_member_is_classified(self):
        rows, _ = self.unclassified(INFRA_DIR)
        self.assertEqual(rows, {}, "real tests/infra members without exactly one valid pragma")

    # (10)
    def test_write_member_stamps_through_the_lib(self):
        text = SHEBANG + "# fixture member\nexit 0\n"
        for b in BUCKETS:
            with self.subTest(bucket=b):
                name = f"test_w_{b.replace('-', '_')}.sh"
                path = self.infra / name
                run_all_fixture.write_member(path, b, text)
                self.assertTrue(path.stat().st_mode & stat.S_IXUSR)
                lines = path.read_text().splitlines(keepends=True)
                self.assertEqual(lines[1], pragma(b))
                self.assertEqual("".join(lines[:1] + lines[2:]), text)
                proc = self.bucket(b)
                self.assertEqual(proc.returncode, 0, proc.stderr)
                self.assertIn(name, proc.stdout.splitlines())
        rows, _ = self.unclassified()
        self.assertEqual(rows, {})

    def test_write_member_raises_on_a_refused_stamp(self):
        path = self.infra / "test_w.sh"
        with self.assertRaises(subprocess.CalledProcessError):
            run_all_fixture.write_member(path, "poool", SHEBANG + BODY)


if __name__ == "__main__":
    unittest.main(verbosity=2)
