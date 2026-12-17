#!/usr/bin/env python3
"""
scripts/tree-sitter-generate.sh answers an up-to-date src/ without a tree-sitter
CLI on PATH, needs one for any generation, and ignores TREE_SITTER_BIN. Task 10264.

It also pins the script's read-only `--check` (S18 lambda, task 9109): `--check`
answers whether src/ is current without ever running a CLI, exiting 0 when it is
and 1 when it is not, and it takes no lock and writes nothing under
tree-sitter-reify/ either way. Its stale cases run with a CLI ON PATH, so a
`--check` that generated would be observable as a stub run and changed bytes.
A failing hasher still answers exactly 1, and an unknown or second argument is
refused with exit 2 before anything is generated.
"""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]

FIXTURE_GRAMMAR_JS = (
    "module.exports = grammar({name: 'fixture', rules: {source_file: $ => 'a'}});\n"
)

# The stub CLI both hermetic members of the generate script copy (shared with
# test_verify_semaphore_e2e.sh). Every run appends a line to "<copy>.runs".
STUB_CLI = REPO_ROOT / "tests" / "infra" / "fixtures" / "tree_sitter_stub_cli.sh"


def _generate_script_copy_set() -> list:
    """tree-sitter-generate.sh plus every lib it sources, from derive_source_closure."""
    closure = subprocess.run(
        [
            "bash",
            "-c",
            'source "$1" && derive_source_closure "$2" tree-sitter-generate.sh',
            "_",
            str(REPO_ROOT / "tests" / "infra" / "copy_list_preflight_lib.sh"),
            str(REPO_ROOT / "scripts"),
        ],
        capture_output=True,
        text=True,
    )
    if closure.returncode != 0 or not closure.stdout.strip():
        raise AssertionError(
            "derive_source_closure found no libs for tree-sitter-generate.sh: "
            + _output(closure)
        )
    return ["tree-sitter-generate.sh", *closure.stdout.split()]


def _fixture_root(scratch: Path, script_copy_set: list) -> Path:
    root = scratch / "root"
    (root / "scripts").mkdir(parents=True)
    for name in script_copy_set:
        shutil.copy(REPO_ROOT / "scripts" / name, root / "scripts" / name)
    grammar_dir = root / "tree-sitter-reify"
    (grammar_dir / "src").mkdir(parents=True)
    (grammar_dir / "grammar.js").write_text(FIXTURE_GRAMMAR_JS)
    return root


def _write_stub_cli(directory: Path) -> Path:
    directory.mkdir(parents=True, exist_ok=True)
    stub = directory / "tree-sitter"
    shutil.copy(STUB_CLI, stub)
    stub.chmod(0o755)
    return stub


def _masked_path(directory: Path) -> str:
    directory.mkdir(parents=True, exist_ok=True)
    for entry in os.environ.get("PATH", "").split(os.pathsep):
        if not entry or not os.path.isdir(entry):
            continue
        for name in sorted(os.listdir(entry)):
            if name == "tree-sitter":
                continue
            source = os.path.join(entry, name)
            link = directory / name
            if os.path.isdir(source) or not os.access(source, os.X_OK):
                continue
            if os.path.lexists(link):
                continue
            os.symlink(source, link)
    return str(directory)


def _run(root: Path, env: dict, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["bash", str(root / "scripts" / "tree-sitter-generate.sh"), *args],
        cwd=root,
        env=env,
        capture_output=True,
        text=True,
    )


def _output(result: subprocess.CompletedProcess) -> str:
    return f"rc={result.returncode}\nstdout:\n{result.stdout}\nstderr:\n{result.stderr}"


class TreeSitterGenerateWithoutCliTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        masked_dir = Path(tempfile.mkdtemp(prefix="ts-generate-without-cli-path-"))
        cls.addClassCleanup(shutil.rmtree, masked_dir, True)
        cls.masked_path = _masked_path(masked_dir)
        if shutil.which("tree-sitter", path=cls.masked_path) is not None:
            raise AssertionError(
                f"the masked PATH dir {cls.masked_path} still resolves a tree-sitter"
            )
        cls.script_copy_set = _generate_script_copy_set()

    def setUp(self) -> None:
        scratch = Path(tempfile.mkdtemp(prefix="ts-generate-without-cli-"))
        self.addCleanup(shutil.rmtree, scratch, True)
        self.root = _fixture_root(scratch, self.script_copy_set)
        self.src = self.root / "tree-sitter-reify" / "src"
        stub_dir = scratch / "stub-bin"
        stub = _write_stub_cli(stub_dir)
        self.marker = stub_dir / "tree-sitter.runs"

        self.stub_env = dict(
            os.environ, PATH=f"{stub_dir}{os.pathsep}{os.environ['PATH']}"
        )
        stub_env = self.stub_env
        generated = _run(self.root, stub_env)
        self.assertEqual(generated.returncode, 0, _output(generated))
        current = _run(self.root, stub_env)
        self.assertEqual(current.returncode, 0, _output(current))
        self.assertIn("up to date", current.stdout, _output(current))
        self.assertEqual(self._stub_runs(), 1)

        self.masked_env = dict(os.environ, PATH=self.masked_path, TREE_SITTER_BIN=str(stub))

    def _stub_runs(self) -> int:
        return len(self.marker.read_text().splitlines())

    def _assert_refused_naming_the_cli(self, result: subprocess.CompletedProcess) -> None:
        self.assertNotEqual(result.returncode, 0, _output(result))
        self.assertIn("tree-sitter CLI not found", result.stderr, _output(result))
        self.assertEqual(self._stub_runs(), 1, "TREE_SITTER_BIN's stub ran")

    def test_a_current_src_needs_no_cli_on_path(self) -> None:
        result = _run(self.root, self.masked_env)
        self.assertEqual(result.returncode, 0, _output(result))
        self.assertIn("up to date", result.stdout, _output(result))

    def test_a_stale_src_without_a_cli_on_path_is_refused_naming_the_cli(self) -> None:
        grammar_stamp = self.src / ".grammar_hash.stamp"
        stamp_before = grammar_stamp.read_text()
        with (self.root / "tree-sitter-reify" / "grammar.js").open("a") as grammar:
            grammar.write("// edited\n")

        result = _run(self.root, self.masked_env)

        self._assert_refused_naming_the_cli(result)
        self.assertEqual(grammar_stamp.read_text(), stamp_before)

    def test_force_without_a_cli_on_path_is_refused_naming_the_cli(self) -> None:
        result = _run(self.root, self.masked_env, "--force")
        self._assert_refused_naming_the_cli(result)

    def _tree_snapshot(self) -> dict:
        """Every path under tree-sitter-reify/, directories included."""
        grammar_dir = self.root / "tree-sitter-reify"
        snapshot = {}
        for path in sorted(grammar_dir.rglob("*")):
            relpath = str(path.relative_to(grammar_dir))
            if path.is_dir() and not path.is_symlink():
                snapshot[relpath] = "<dir>"
            else:
                snapshot[relpath] = path.read_bytes()
        return snapshot

    def _remove_leftover_lock(self) -> None:
        # setUp's generate leaves the flock file behind; with it gone, any lock
        # --check took (flock file or mkdir fallback dir) shows up in a snapshot.
        (self.src / ".generate.lock").unlink(missing_ok=True)

    def _assert_check_reports_stale_read_only(self) -> None:
        self._remove_leftover_lock()
        before = self._tree_snapshot()

        result = _run(self.root, self.stub_env, "--check")

        self.assertEqual(result.returncode, 1, _output(result))
        self.assertEqual(self._stub_runs(), 1, "--check ran the CLI")
        self.assertEqual(
            self._tree_snapshot(), before, "--check wrote under tree-sitter-reify/"
        )

    def test_check_exits_0_on_a_current_src_without_a_cli_on_path(self) -> None:
        self._remove_leftover_lock()
        before = self._tree_snapshot()

        result = _run(self.root, self.masked_env, "--check")

        self.assertEqual(result.returncode, 0, _output(result))
        self.assertEqual(self._stub_runs(), 1, "--check ran the CLI")
        self.assertEqual(
            self._tree_snapshot(), before, "--check wrote under tree-sitter-reify/"
        )

    def test_check_exits_1_when_an_output_is_edited_after_stamping(self) -> None:
        with (self.src / "parser.c").open("a") as parser:
            parser.write("/* edited after stamping */\n")
        self._assert_check_reports_stale_read_only()

    def test_check_exits_1_when_the_outputs_are_unattested(self) -> None:
        (self.src / ".generated_outputs.stamp").unlink()
        self._assert_check_reports_stale_read_only()

    def test_check_exits_1_when_grammar_js_changes_after_stamping(self) -> None:
        with (self.root / "tree-sitter-reify" / "grammar.js").open("a") as grammar:
            grammar.write("// edited\n")
        self._assert_check_reports_stale_read_only()

    def test_check_exits_exactly_1_when_the_hasher_fails(self) -> None:
        # A hasher that fails with a status other than 1 aborts the script at
        # its grammar-hash assignment (set -e); --check still answers exactly 1.
        failing_hasher_dir = self.root.parent / "failing-hasher-bin"
        failing_hasher_dir.mkdir()
        for name in ("sha256sum", "shasum"):
            hasher = failing_hasher_dir / name
            hasher.write_text("#!/bin/sh\nexit 3\n")
            hasher.chmod(0o755)
        env = dict(
            self.stub_env,
            PATH=f"{failing_hasher_dir}{os.pathsep}{self.stub_env['PATH']}",
        )
        self._remove_leftover_lock()
        before = self._tree_snapshot()

        result = _run(self.root, env, "--check")

        self.assertEqual(result.returncode, 1, _output(result))
        self.assertEqual(self._stub_runs(), 1, "--check ran the CLI")
        self.assertEqual(
            self._tree_snapshot(), before, "--check wrote under tree-sitter-reify/"
        )

    def test_an_unknown_or_second_argument_is_refused_without_generating(self) -> None:
        # grammar.js is edited first, so any argument list that fell through to
        # a normal run would generate: a stub run and changed bytes.
        with (self.root / "tree-sitter-reify" / "grammar.js").open("a") as grammar:
            grammar.write("// edited\n")
        self._remove_leftover_lock()
        before = self._tree_snapshot()

        for args in (("--chek",), ("--force", "--check"), ("--check", "--force")):
            with self.subTest(args=args):
                result = _run(self.root, self.stub_env, *args)

                self.assertEqual(result.returncode, 2, _output(result))
                self.assertIn("Usage:", result.stderr, _output(result))
                self.assertEqual(self._stub_runs(), 1, f"{args} ran the CLI")
                self.assertEqual(
                    self._tree_snapshot(), before, f"{args} wrote under tree-sitter-reify/"
                )


if __name__ == "__main__":
    unittest.main()
