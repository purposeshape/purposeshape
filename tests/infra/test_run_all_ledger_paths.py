#!/usr/bin/env python3
"""
test_run_all_ledger_paths.py — run_all.sh's two durable ledgers live in the
verify host's own main checkout, not at a path pinned for every host
(task 11421).

tests/infra/run-all-ledger-paths-lib.sh owns where the flaky ledger and the
content-skip state live:
  - run_all_flaky_ledger_path <anchor> <repo-root>
  - run_all_skip_state_path <anchor>
  - run_all_ledgers_main_checkout_unresolved <anchor>, which succeeds only
    when the knob below is on and no main checkout resolves
An explicit non-empty REIFY_RUN_ALL_FLAKY_LEDGER / REIFY_RUN_ALL_SKIP_STATE
wins. Otherwise REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1 puts both under
<main checkout of the anchor>/data/verify-logs/. Otherwise the flaky ledger
falls back to <repo-root>/data/verify-logs/ and the skip state is empty, which
keeps the content-skip engine inert.

The suite drives those functions through `bash -c 'source <lib>; ...'`
against a main checkout under <base>/home/verify/src/reify and a linked
worktree of it, the layout of a remote verify host. It never runs run_all.sh.

The only time bound is a hang guard on the subprocesses.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_run_all_ledger_paths.sh.
"""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from verify_ledger_env import hermetic_env  # noqa: E402  (imported after sys.path manipulation)

LIB = INFRA_DIR / "run-all-ledger-paths-lib.sh"

HANG_GUARD_S = 60
KNOB = "REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT"
FLAKY = "REIFY_RUN_ALL_FLAKY_LEDGER"
SKIP_STATE = "REIFY_RUN_ALL_SKIP_STATE"


def base_env(base):
    env = {
        k: v
        for k, v in hermetic_env().items()
        if not k.startswith("REIFY_RUN_ALL_") and k != "REIFY_MAIN_CHECKOUT"
    }
    env["HOME"] = str(base / "home" / "verify")
    # A plain dir under the base must not resolve into a repo enclosing TMPDIR.
    env["GIT_CEILING_DIRECTORIES"] = os.path.realpath(base)
    return env


def git(env, *args):
    subprocess.run(
        ["git", *args],
        env=env,
        check=True,
        capture_output=True,
        text=True,
        timeout=HANG_GUARD_S,
    )


class LedgerPaths(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls._tmp = tempfile.TemporaryDirectory(prefix="reify-ledger-paths.")
        cls.base = Path(cls._tmp.name)
        env = base_env(cls.base)
        Path(env["HOME"]).mkdir(parents=True)

        cls.main = cls.base / "home" / "verify" / "src" / "reify"
        (cls.main / "tests" / "infra").mkdir(parents=True)
        (cls.main / "tests" / "infra" / "README").write_text("fixture\n")
        git(env, "-C", str(cls.main), "init", "-q")
        for key, value in (
            ("user.email", "fixture@example.invalid"),
            ("user.name", "fixture"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ):
            git(env, "-C", str(cls.main), "config", key, value)
        git(env, "-C", str(cls.main), "add", "-A")
        git(env, "-C", str(cls.main), "commit", "-q", "-m", "fixture")

        cls.linked = cls.main / ".worktrees" / "_merge-verify"
        git(env, "-C", str(cls.main), "worktree", "add", "-q", "--detach", str(cls.linked))

        cls.plain = cls.base / "plain"
        cls.plain.mkdir()

        cls.main_real = os.path.realpath(cls.main)
        cls.main_skip_state = f"{cls.main_real}/data/verify-logs/run-all-skip-state.json"
        cls.main_flaky = f"{cls.main_real}/data/verify-logs/flaky-ledger.jsonl"
        cls.plain_flaky = f"{cls.plain}/data/verify-logs/flaky-ledger.jsonl"

    @classmethod
    def tearDownClass(cls):
        cls._tmp.cleanup()

    def run_lib(self, function, *args, **knobs):
        env = base_env(self.base)
        env.update(knobs)
        return subprocess.run(
            ["bash", "-c", 'source "$1"; shift; "$@"', "_", str(LIB), function, *map(str, args)],
            env=env,
            capture_output=True,
            text=True,
            timeout=HANG_GUARD_S,
            check=False,
        )

    def call(self, function, *args, **knobs):
        proc = self.run_lib(function, *args, **knobs)
        self.assertEqual(proc.returncode, 0, f"{function} rc: stderr={proc.stderr!r}")
        return proc.stdout.rstrip("\n")

    def unresolved(self, anchor, **knobs):
        return self.run_lib("run_all_ledgers_main_checkout_unresolved", anchor, **knobs).returncode == 0

    def skip_state(self, anchor, **knobs):
        return self.call("run_all_skip_state_path", anchor, **knobs)

    def flaky(self, anchor, repo_root, **knobs):
        return self.call("run_all_flaky_ledger_path", anchor, repo_root, **knobs)

    def test_knob_on_from_linked_worktree_names_the_main_checkout(self):
        anchor = self.linked / "tests" / "infra"
        self.assertEqual(self.skip_state(anchor, **{KNOB: "1"}), self.main_skip_state)
        self.assertEqual(self.flaky(anchor, self.plain, **{KNOB: "1"}), self.main_flaky)

    def test_knob_on_from_the_main_checkout_itself(self):
        self.assertEqual(self.skip_state(self.main, **{KNOB: "1"}), self.main_skip_state)
        self.assertEqual(self.flaky(self.main, self.plain, **{KNOB: "1"}), self.main_flaky)

    def test_explicit_paths_win_over_the_knob(self):
        anchor = self.linked / "tests" / "infra"
        knobs = {KNOB: "1", SKIP_STATE: "/x/state", FLAKY: "/x/ledger"}
        self.assertEqual(self.skip_state(anchor, **knobs), "/x/state")
        self.assertEqual(self.flaky(anchor, self.plain, **knobs), "/x/ledger")

    def test_empty_explicit_paths_count_as_unset(self):
        anchor = self.linked / "tests" / "infra"
        knobs = {KNOB: "1", SKIP_STATE: "", FLAKY: ""}
        self.assertEqual(self.skip_state(anchor, **knobs), self.main_skip_state)
        self.assertEqual(self.flaky(anchor, self.plain, **knobs), self.main_flaky)

    def test_knob_unset_leaves_skip_state_empty_and_flaky_at_repo_root(self):
        anchor = self.linked / "tests" / "infra"
        self.assertEqual(self.skip_state(anchor), "")
        self.assertEqual(self.flaky(anchor, self.plain), self.plain_flaky)

    def test_knob_values_other_than_1_are_off(self):
        anchor = self.linked / "tests" / "infra"
        for value in ("0", "true", ""):
            with self.subTest(knob=value):
                self.assertEqual(self.skip_state(anchor, **{KNOB: value}), "")
                self.assertEqual(self.flaky(anchor, self.plain, **{KNOB: value}), self.plain_flaky)

    def test_knob_on_with_a_non_git_anchor_falls_back(self):
        self.assertEqual(self.skip_state(self.plain, **{KNOB: "1"}), "")
        self.assertEqual(self.flaky(self.plain, self.plain, **{KNOB: "1"}), self.plain_flaky)

    def test_unresolved_only_when_the_knob_is_on_and_nothing_resolves(self):
        self.assertTrue(self.unresolved(self.plain, **{KNOB: "1"}))
        self.assertFalse(self.unresolved(self.linked / "tests" / "infra", **{KNOB: "1"}))
        self.assertFalse(self.unresolved(self.plain))
        self.assertFalse(self.unresolved(self.plain, **{KNOB: "0"}))

    def test_sourcing_without_lib_main_checkout_fails_but_keeps_the_caller_alive(self):
        orphan_infra = self.base / "orphan" / "tests" / "infra"
        orphan_infra.mkdir(parents=True)
        orphan_lib = orphan_infra / LIB.name
        orphan_lib.write_text(LIB.read_text())
        proc = subprocess.run(
            [
                "bash",
                "-c",
                'source "$1"; echo "source-rc=$?"; declare -F run_all_skip_state_path || echo undefined',
                "_",
                str(orphan_lib),
            ],
            env=base_env(self.base),
            capture_output=True,
            text=True,
            timeout=HANG_GUARD_S,
            check=False,
        )
        self.assertEqual(proc.returncode, 0, f"stderr={proc.stderr!r}")
        self.assertEqual(proc.stdout.split(), ["source-rc=1", "undefined"])
        self.assertIn("lib_main_checkout.sh", proc.stderr)


if __name__ == "__main__":
    unittest.main()
