#!/usr/bin/env python3
"""
test_run_all_content_skip_lib.py — tests/infra/run_all_content_skip_lib.sh,
alone (task 8689, run-all-runner δ).

The lib is run_all.sh's content-addressed per-member SKIP engine (task 5273):
`_ra_skip_engine <infra-dir> <inbound-role> [member...]` prints its decision
lines and returns the kept members in _RA_SKIP_KEPT, and
`_ra_skip_state_write [failed-name...]` writes the post-run state ledger from
the verdict the last engine call left in the lib's own state. The state path
derives from <infra-dir> through run-all-ledger-paths-lib.sh; the lib reads no
run_all.sh global.

Every case goes through run_all_lib_probe.run_lib: a fresh strict bash that
sources only this lib and calls its functions with arguments, so a read of a
run_all.sh global on an exercised path aborts the case. Each body ends by
printing the kept list one per line after KEPT_MARKER, so stdout splits into
decision lines and the kept list.

The fixture follows tests/infra/test_run_all_content_skip.sh (which drives
run_all.sh end to end over the same engine): a git repo holding the members
and a closures manifest, and a state ledger outside the repo.

The only time bound is the probe's hang guard.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_all_content_skip_lib.sh.
"""

import os
import shutil
import sys
import tempfile
import time
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from run_all_lib_probe import fixture_git, run_lib  # noqa: E402  (imported after sys.path manipulation)

LIB = INFRA_DIR / "run_all_content_skip_lib.sh"

KEPT_MARKER = "--KEPT--"
ENGINE_BODY = (
    '_ra_skip_engine "$1" "$2" test_a.sh test_b.sh; '
    f'echo "{KEPT_MARKER}"; '
    'for _k in ${_RA_SKIP_KEPT[@]+"${_RA_SKIP_KEPT[@]}"}; do echo "$_k"; done'
)
MEMBER = "#!/usr/bin/env bash\nexit 0\n"

NEEDS_FLOCK = unittest.skipUnless(
    shutil.which("flock") is not None, "flock not on PATH; the state write fails open without it")


class ContentSkipLib(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="reify-content-skip-lib.")
        self.addCleanup(self._tmp.cleanup)
        self.base = Path(os.path.realpath(self._tmp.name))
        # A plain dir under the base must not resolve into a repo enclosing TMPDIR.
        self.ceiling = {"GIT_CEILING_DIRECTORIES": str(self.base)}
        self.repo = self.base / "repo"
        self.infra = self.repo / "tests" / "infra"
        self.infra.mkdir(parents=True)
        for name in ("test_a.sh", "test_b.sh"):
            (self.infra / name).write_text(MEMBER, encoding="utf-8")
        self.closures = self.infra / "closures.manifest"
        self.closures.write_text("test_a.sh\n", encoding="utf-8")
        self.git("init", "-q")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "fixture")
        self.state = self.base / "state" / "run-all-skip-state"

    def git(self, *args):
        return fixture_git(self.repo, *args, **self.ceiling)

    def head(self):
        return self.git("rev-parse", "HEAD").strip()

    def engine(self, infra=None, role="merge", body=ENGINE_BODY, **env):
        """(decision lines, kept members, stderr) of one engine call."""
        env = {**self.ceiling, "RUN_ALL_SKIP_CLOSURES_MANIFEST": str(self.closures), **env}
        proc = run_lib(LIB, body, infra or self.infra, role, **env)
        self.assertEqual(proc.returncode, 0, f"rc={proc.returncode} stderr={proc.stderr!r}")
        lines = proc.stdout.splitlines()
        self.assertIn(KEPT_MARKER, lines, proc.stdout)
        cut = lines.index(KEPT_MARKER)
        return lines[:cut], lines[cut + 1:], proc.stderr

    def active(self, **env):
        return {"REIFY_RUN_ALL_CONTENT_SKIP": "1", "REIFY_RUN_ALL_SKIP_STATE": str(self.state), **env}

    def clean_state(self):
        """A state ledger from which the engine, active, skips test_a.sh as content-clean."""
        self.write_state(f"__MERGES__ 0\ntest_a.sh {self.head()} {int(time.time())} 0\n")

    def write_state(self, text):
        self.state.parent.mkdir(parents=True, exist_ok=True)
        self.state.write_text(text, encoding="utf-8")

    def state_lines(self):
        return self.state.read_text(encoding="utf-8").splitlines()

    # ── Sourcing ─────────────────────────────────────────────────────────
    def test_sourcing_alone_is_clean(self):
        proc = run_lib(LIB, ":", **self.ceiling)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(proc.stderr, "")
        self.assertEqual(proc.stdout, "")

    # ── The production-inert gate ────────────────────────────────────────
    def test_inert_without_both_keys_and_a_state_path(self):
        # Each case misses exactly one of the gate's three conditions. The two
        # key cases carry a resolving state path over a content-clean row for
        # test_a.sh, the state test_content_clean_mapped_member_is_skipped
        # skips it from, so the missing key is the only reason nothing skips.
        self.clean_state()
        state = {"REIFY_RUN_ALL_SKIP_STATE": str(self.state)}
        cases = {
            "knob unset": ("merge", state),
            "role task": ("task", {"REIFY_RUN_ALL_CONTENT_SKIP": "1", **state}),
            "no state path": ("merge", {"REIFY_RUN_ALL_CONTENT_SKIP": "1"}),
        }
        for label, (role, env) in cases.items():
            with self.subTest(label):
                decisions, kept, _ = self.engine(role=role, **env)
                self.assertEqual(decisions, [])
                self.assertEqual(kept, ["test_a.sh", "test_b.sh"])

    # ── Standing down for dark-factory's test-unit cache (task 12931) ────
    def test_stands_down_while_the_test_cache_has_infra_on(self):
        for on in ("infra", "rust,infra,gui"):
            session = {"DF_VERIFY_UNITS": "/the/client", "DF_VERIFY_UNITS_ON": on}
            for write in ("_ra_skip_state_write", "_ra_skip_state_write test_a.sh"):
                with self.subTest(on=on, write=write):
                    self.clean_state()
                    before = (self.state.read_bytes(), self.state.stat().st_mtime_ns)
                    self.assertEqual(
                        self.engine(body=f"{ENGINE_BODY}; {write}", **self.active(**session)),
                        ([], ["test_a.sh", "test_b.sh"], ""))
                    self.assertEqual((self.state.read_bytes(), self.state.stat().st_mtime_ns), before)
                    self.assertEqual([p.name for p in self.state.parent.iterdir()], [self.state.name])
            with self.subTest(on=on, ledger="absent"):
                shutil.rmtree(self.state.parent)
                self.assertEqual(
                    self.engine(body=f"{ENGINE_BODY}; _ra_skip_state_write", **self.active(**session)),
                    ([], ["test_a.sh", "test_b.sh"], ""))
                self.assertFalse(self.state.parent.exists())

    @NEEDS_FLOCK
    def test_skips_as_before_unless_a_session_has_infra_on(self):
        client = {"DF_VERIFY_UNITS": "/the/client"}
        sessions = {
            "log mode, empty": {**client, "DF_VERIFY_UNITS_ON": ""},
            "log mode, unset": client,
            "other classes on": {**client, "DF_VERIFY_UNITS_ON": "rust,gui"},
            "a class that only contains the word": {**client, "DF_VERIFY_UNITS_ON": "infrared"},
            "no client": {"DF_VERIFY_UNITS_ON": "infra"},
            "an empty client": {"DF_VERIFY_UNITS": "", "DF_VERIFY_UNITS_ON": "infra"},
        }
        for label, session in sessions.items():
            with self.subTest(label):
                self.clean_state()
                decisions, kept, _ = self.engine(
                    body=f"{ENGINE_BODY}; _ra_skip_state_write", **self.active(**session))
                self.assertEqual(decisions[0], f"SKIP (content-clean): test_a.sh green={self.head()}")
                self.assertEqual(kept, ["test_b.sh"])
                self.assertEqual(self.state_lines()[0], "__MERGES__ 1")

    def test_unresolved_ledgers_knob_warns_and_keeps_all(self):
        plain = self.base / "plain" / "tests" / "infra"
        plain.mkdir(parents=True)
        decisions, kept, _ = self.engine(
            infra=plain,
            REIFY_RUN_ALL_CONTENT_SKIP="1",
            REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT="1")
        (line,) = decisions
        self.assertTrue(line.startswith(
            "WARNING: run_all.sh content-skip: REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1 "
            f"but no main checkout resolves from '{plain}'"), line)
        self.assertIn("flaky ledger at '", line)
        self.assertTrue(line.endswith("/data/verify-logs/flaky-ledger.jsonl'"), line)
        self.assertEqual(kept, ["test_a.sh", "test_b.sh"])

    # ── Storm-escape and self-heal ───────────────────────────────────────
    @NEEDS_FLOCK
    def test_absent_state_runs_the_full_pool_and_self_heals(self):
        decisions, kept, _ = self.engine(
            body=ENGINE_BODY + "; _ra_skip_state_write", **self.active())
        self.assertEqual(decisions, [
            f"WARNING: run_all.sh content-skip: state '{self.state}' absent or unparseable "
            "— running full pool (no skips this run)",
        ])
        self.assertEqual(kept, ["test_a.sh", "test_b.sh"])
        self.assertEqual(self.state_lines()[0], "__MERGES__ 1")

    # ── Skip and failed write ────────────────────────────────────────────
    def test_content_clean_mapped_member_is_skipped(self):
        green = self.head()
        self.write_state(f"__MERGES__ 0\ntest_a.sh {green} {int(time.time())} 0\n")
        decisions, kept, _ = self.engine(**self.active())
        self.assertEqual(decisions, [
            f"SKIP (content-clean): test_a.sh green={green}",
            "RUN (unmapped): test_b.sh",
        ])
        self.assertEqual(kept, ["test_b.sh"])

    @NEEDS_FLOCK
    def test_failed_member_loses_its_row_and_the_counter_bumps(self):
        green = self.head()
        self.write_state(f"__MERGES__ 0\ntest_a.sh {green} {int(time.time())} 0\n")
        (self.infra / "test_a.sh").write_text(MEMBER + "# changed\n", encoding="utf-8")
        self.git("commit", "-q", "-am", "touch test_a.sh")
        decisions, kept, _ = self.engine(
            body=ENGINE_BODY + "; _ra_skip_state_write test_a.sh", **self.active())
        self.assertEqual(decisions, [
            "RUN (delta): test_a.sh touched=tests/infra/test_a.sh",
            "RUN (unmapped): test_b.sh",
        ])
        self.assertEqual(kept, ["test_a.sh", "test_b.sh"])
        lines = self.state_lines()
        self.assertEqual(lines[0], "__MERGES__ 1")
        self.assertFalse([l for l in lines if l.split()[0] == "test_a.sh"], lines)


if __name__ == "__main__":
    unittest.main()
