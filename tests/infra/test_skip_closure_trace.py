#!/usr/bin/env python3
"""
test_skip_closure_trace.py — the content-skip trace audit tool,
tests/infra/skip_closure_trace.py (task 12224).

The tool runs one member under strace and reports the tracked repo paths the
member read that its computed closure (skip_closures_guard.closures()) does
not cover: the extras a closures row must declare. These cases pin its strace
log parser on canned lines, its coverage rule, and (where strace is usable on
this host) its CLI end to end on a fixture repo.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_skip_closure_trace.sh.
"""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from skip_closure_trace import Read, parse_reads, strace_usable, uncovered  # noqa: E402
from tree_under_test import scratch_git  # noqa: E402

TOOL = INFRA_DIR / "skip_closure_trace.py"
TOP = "/repo"
TRACKED = frozenset(
    {
        "tests/infra/x.sh",
        "tests/infra/run_all.sh",
        "scripts/lib.sh",
        "scripts/sub/tool.sh",
        "docs/fixture.md",
        "data/x.txt",
    }
)
GIT_DIRS = ("/repo/.git", "/store/.git")


def parse(*lines, tracked=TRACKED, git_dirs=GIT_DIRS):
    return parse_reads(list(lines), TOP, tracked, git_dirs)


class Parser(unittest.TestCase):
    def test_openat_return_annotation_names_the_file(self):
        reads = parse(
            '4242 openat(AT_FDCWD</repo/tests>, "infra/x.sh", O_RDONLY) = 3</repo/tests/infra/x.sh>'
        )
        self.assertEqual(reads, [Read("file", "tests/infra/x.sh")])

    def test_failed_and_fdless_calls_resolve_against_cwd(self):
        reads = parse(
            '4242 newfstatat(AT_FDCWD</repo/scripts>, "lib.sh", 0x7ffd, 0) = -1 ENOENT (No such file or directory)',
            '4243 faccessat2(AT_FDCWD</repo>, "data/x.txt", R_OK, AT_EACCESS) = 0',
            '4244 openat(AT_FDCWD</repo/tests/infra>, "../../scripts/sub/tool.sh", O_RDONLY) = -1 EACCES (Permission denied)',
        )
        self.assertEqual(
            reads,
            [Read("file", "data/x.txt"), Read("file", "scripts/lib.sh"), Read("file", "scripts/sub/tool.sh")],
        )

    def test_absolute_first_argument_and_execve(self):
        reads = parse(
            '4242 execve("/repo/scripts/sub/tool.sh", ["/repo/scripts/sub/tool.sh"], 0x7ffd /* 30 vars */) = 0',
            '4243 statfs("/repo/data/x.txt", 0x7ffd) = 0',
        )
        self.assertEqual(reads, [Read("file", "data/x.txt"), Read("file", "scripts/sub/tool.sh")])

    def test_outside_and_untracked_paths_ignored(self):
        reads = parse(
            '4242 openat(AT_FDCWD</repo>, "/usr/lib/libc.so.6", O_RDONLY|O_CLOEXEC) = 3</usr/lib/libc.so.6>',
            '4242 openat(AT_FDCWD</tmp/x>, "local.txt", O_RDONLY) = 3</tmp/x/local.txt>',
            '4242 openat(AT_FDCWD</repo>, "scratch/untracked.txt", O_RDONLY) = 3</repo/scratch/untracked.txt>',
            '4242 openat(AT_FDCWD</repo>, "/repository/data/x.txt", O_RDONLY) = 3</repository/data/x.txt>',
            '4242 --- SIGCHLD {si_signo=SIGCHLD, si_code=CLD_EXITED, si_pid=4243} ---',
            "4242 +++ exited with 0 +++",
        )
        self.assertEqual(reads, [])

    def test_tracked_directory_open_is_a_dir_read(self):
        reads = parse(
            '4242 openat(AT_FDCWD</repo/tests>, "../scripts", O_RDONLY|O_NONBLOCK|O_CLOEXEC|O_DIRECTORY) = 3</repo/scripts>',
            '4243 openat(AT_FDCWD</repo>, "scripts/sub", O_RDONLY) = 3</repo/scripts/sub>',
        )
        self.assertEqual(reads, [Read("dir", "scripts"), Read("dir", "scripts/sub")])

    def test_stat_of_a_directory_is_not_a_read(self):
        reads = parse(
            '4242 newfstatat(AT_FDCWD</repo/tests>, "/repo/tests", {st_mode=S_IFDIR|0775, st_size=80, ...}, 0) = 0',
            '4242 newfstatat(AT_FDCWD</repo>, ".", {st_mode=S_IFDIR|0775, st_size=80, ...}, 0) = 0',
        )
        self.assertEqual(reads, [])

    def test_git_dir_reads_are_git_store(self):
        reads = parse(
            '4242 openat(AT_FDCWD</repo>, "/repo/.git/index", O_RDONLY) = 3</repo/.git/index>',
            '4242 openat(AT_FDCWD</repo>, ".git/objects/ab/cdef", O_RDONLY) = 4</repo/.git/objects/ab/cdef>',
            '4242 openat(AT_FDCWD</repo>, "/store/.git/objects/pack/p.idx", O_RDONLY) = 5</store/.git/objects/pack/p.idx>',
        )
        self.assertEqual(reads, [Read("git-store", "index"), Read("git-store", "objects")])

    def test_unfinished_and_resumed_lines(self):
        reads = parse(
            '4242 openat(AT_FDCWD</repo/scripts>, "lib.sh", O_RDONLY <unfinished ...>',
            "4243 <... openat resumed>) = 3</repo/data/x.txt>",
        )
        self.assertEqual(reads, [Read("file", "data/x.txt"), Read("file", "scripts/lib.sh")])


class Coverage(unittest.TestCase):
    def test_uncovered_uses_the_guard_covered_rule(self):
        reads = [
            Read("file", "scripts/lib.sh"),
            Read("file", "data/x.txt"),
            Read("dir", "scripts/sub"),
            Read("dir", "docs"),
            Read("git-store", "index"),
        ]
        closure = ("scripts", "data/*.txt", "docs/fixture.md")
        self.assertEqual(uncovered(reads, closure), [Read("dir", "docs"), Read("git-store", "index")])


def fixture_repo(root: Path, files: dict) -> Path:
    for rel, text in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    scratch_git(root, "init", "-q")
    scratch_git(root, "add", "-A")
    scratch_git(root, "commit", "-q", "-m", "fixture")
    return root


@unittest.skipUnless(strace_usable(), "strace is not usable on this host (absent, or ptrace refused)")
class LiveTrace(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="skip-closure-trace-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        fixture_repo(
            self.root,
            {
                "test_out.sh": '#!/usr/bin/env bash\nd=data\ncat "$d/hidden.txt" >/dev/null\nexit 0\n',
                "test_in.sh": "#!/usr/bin/env bash\ncat alpha.txt >/dev/null\nexit 0\n",
                "alpha.txt": "a\n",
                "data/hidden.txt": "h\n",
            },
        )
        self.manifest = self.root / "_closures.manifest"
        self.manifest.write_text("test_out.sh\ntest_in.sh\n")

    def trace(self, *args):
        return subprocess.run(
            [sys.executable, str(TOOL), "--infra-dir", str(self.root), "--manifest", str(self.manifest), *args],
            capture_output=True,
            text=True,
            stdin=subprocess.DEVNULL,
        )

    def test_read_outside_the_closure_exits_1_and_is_named(self):
        result = self.trace("test_out.sh")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("file data/hidden.txt", result.stdout.splitlines())

    def test_reads_inside_the_closure_exit_0(self):
        result = self.trace("test_in.sh")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(result.stdout.strip(), "")

    def test_all_lists_every_tracked_read_with_its_mark(self):
        result = self.trace("--all", "test_out.sh")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        lines = result.stdout.splitlines()
        self.assertIn("uncovered file data/hidden.txt", lines)
        self.assertIn("covered file test_out.sh", lines)

    def test_missing_member_exits_2(self):
        result = self.trace("test_absent.sh")
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
