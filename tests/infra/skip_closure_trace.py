#!/usr/bin/env python3
"""
skip_closure_trace.py — trace one content-skip member and report the tracked
reads its computed closure misses (task 12224; PRD merge-gate-riders §4.1).

run_all.sh skips a mapped member when no path of its closure changed since
the member last passed. tests/infra/skip_closures_guard.py computes that
closure from the member's source, and cannot see a read made through a
variable, a git object, a binary, a directory sweep in walked code or an
import through a sys.path entry added at run time. This tool finds those
reads at audit time: it runs the member as run_all.sh does
(`bash <infra>/<member>`, cwd = the repo toplevel, stdin from /dev/null, git
env scrubbed) under `strace -f -qq -y -e trace=%file,execve`, and maps each
logged path to a tracked repo path:
- file: any call naming a tracked file (opened, executed, stat'ed or probed);
- dir: an OPEN of a tracked directory (O_DIRECTORY, or a path with tracked
  files under it), i.e. a listing; a stat of a directory is not a read;
- git-discovery: what every git command reads to find its repository, under
  the repo's git dir or common dir: any call on HEAD, commondir, config,
  config.worktree or gitdir, and a stat or access (not an open, which lists
  it) of the store dir itself, objects, refs or worktrees. Reported by path;
- git-store: any other call under those dirs (index, refs/heads/<b>,
  packed-refs, objects/<xx>/..., logs, a listing of refs/ or objects/),
  reported by its first component. A member that resolves a ref or reads an
  object shows one of these, since HEAD alone names no commit.
A path is taken from the `= N</abs>` return annotation, from the
`AT_FDCWD<cwd>` (or `<fd><dir>`) annotation plus the relative argument, or
from an absolute first argument. -y prints the caller's cwd on every call, so
a member's chdir needs no tracking. Untracked paths and paths outside the
repo are ignored.

It prints each read the member's closure (skip_closures_guard.closures(),
the guard's covered() rule) does not cover, as `<kind> <path>`: the extras
the member's closures row must declare, or the evidence that the member
belongs in an `# AUDITED-NO-ROW` record (a git-store read is never covered).
A git-discovery read is no closure input, so it is never printed and never
decides the exit status. `--all` prints every read marked covered, uncovered
or ignored (git-discovery), for audit evidence. Exit status: 0 when every
read is covered or ignored, 1 when any is uncovered, 2 when strace is
unusable, the member is missing, or it has no closures row.
The member's own exit status is reported on stderr and decides nothing.

An AUDIT tool, not a gate member: it executes the member under a host tool
(strace, an E2 input), so a gate running it over the real members would cost
their whole wall time and depend on the host. test_skip_closure_trace.sh
tests it on fixtures.
"""

from __future__ import annotations

import argparse
import os
import posixpath
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from skip_closures_guard import CLOSURES_MANIFEST, Repo, closures, covered, git_output, read_rows  # noqa: E402
from verify_ledger_env import hermetic_env  # noqa: E402

STRACE = ("strace", "-f", "-qq", "-y", "-e", "trace=%file,execve")
OPEN_CALLS = frozenset({"open", "openat", "openat2", "creat"})
# Repository discovery (see the module docstring): files read by any call, and dirs only probed.
GIT_DISCOVERY_FILES = frozenset({"HEAD", "commondir", "config", "config.worktree", "gitdir"})
GIT_DISCOVERY_DIRS = frozenset({".", "objects", "refs", "worktrees"})

_PID = re.compile(r"^\d+\s+")
_CALL = re.compile(r"^(?P<call>[a-z_][a-z0-9_]*)\((?P<args>.*)$")
_RETURN = re.compile(r"= \d+<(?P<path>/[^>]*)>\s*$")
_DIRFD_PATH = re.compile(r'^(?:AT_FDCWD|\d+)<(?P<dir>/[^>]*)>, "(?P<path>(?:[^"\\]|\\.)*)"')
_ABS_FIRST = re.compile(r'^"(?P<path>/(?:[^"\\]|\\.)*)"')


@dataclass(frozen=True, order=True)
class Read:
    kind: str
    path: str


def _paths(args: str) -> list[str]:
    """The absolute paths one logged call names: its resolved return and its requested path."""
    found = []
    if match := _RETURN.search(args):
        found.append(match.group("path"))
    if match := _DIRFD_PATH.match(args):
        found.append(posixpath.join(match.group("dir"), match.group("path")))
    elif match := _ABS_FIRST.match(args):
        found.append(match.group("path"))
    return [posixpath.normpath(p) for p in found]


def _git_read(rel: str, is_open: bool) -> Read:
    """The read of `rel`, a path relative to a git dir (`.` for the dir itself)."""
    if rel in GIT_DISCOVERY_FILES or (rel in GIT_DISCOVERY_DIRS and not is_open):
        return Read("git-discovery", rel)
    return Read("git-store", rel.split("/", 1)[0])


def parse_reads(lines, toplevel: str, tracked, dirs, git_dirs=()) -> list[Read]:
    """The tracked reads in strace `-f -qq -y` log lines, sorted and unique (see the module
    docstring). `dirs` is the tracked directory set (skip_closures_guard.Repo.dirs)."""
    top = posixpath.normpath(toplevel)
    stores = sorted((posixpath.normpath(g) for g in git_dirs), key=len, reverse=True)
    tracked = frozenset(tracked)
    reads: set[Read] = set()
    for raw in lines:
        line = _PID.sub("", raw.rstrip("\n"), count=1)
        if line.startswith("<... "):
            call, args, is_open = "", line, " openat resumed>" in line or " open resumed>" in line
        elif match := _CALL.match(line):
            call, args = match.group("call"), match.group("args")
            is_open = call in OPEN_CALLS
        else:
            continue
        for path in _paths(args):
            store = next((g for g in stores if path == g or path.startswith(g + "/")), None)
            if store is not None:
                reads.add(_git_read(path[len(store) + 1 :] or ".", is_open))
                continue
            if path != top and not path.startswith(top + "/"):
                continue
            rel = path[len(top) + 1 :] or "."
            if rel in tracked:
                reads.add(Read("file", rel))
            elif rel in dirs and (is_open or "O_DIRECTORY" in args) and call != "execve":
                reads.add(Read("dir", rel))
    return sorted(reads)


def uncovered(reads, closure) -> list[Read]:
    """The reads closure does not cover (skip_closures_guard.covered): a git-store read always,
    a git-discovery read never."""
    return [
        r
        for r in reads
        if r.kind == "git-store" or (r.kind != "git-discovery" and not covered(r.path, closure))
    ]


def strace_usable() -> bool:
    """True iff strace is on PATH and can trace a child here (ptrace may be refused)."""
    if shutil.which("strace") is None:
        return False
    try:
        probe = subprocess.run(
            [*STRACE, "-o", os.devnull, "true"],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
    except (OSError, subprocess.SubprocessError):
        return False
    return probe.returncode == 0


def _git_dirs(infra: Path) -> tuple[str, ...]:
    out = git_output(infra, "rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir")
    return tuple(os.path.realpath(line) for line in out.decode().splitlines() if line)


def _trace(infra: Path, member: str, toplevel: Path, log: Path) -> int:
    return subprocess.run(
        [*STRACE, "-o", str(log), "bash", str(infra / member)],
        cwd=toplevel,
        stdin=subprocess.DEVNULL,
        stdout=sys.stderr.fileno(),
        env=hermetic_env(DF_VERIFY_ROLE="task"),
    ).returncode


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(
        description="Run one content-skip member under strace; print the tracked reads its "
        "computed closure misses (exit 1 if any, 2 if it cannot trace).",
    )
    parser.add_argument("--infra-dir", type=Path, default=INFRA_DIR)
    parser.add_argument("--manifest", type=Path, help=f"default: <infra-dir>/{CLOSURES_MANIFEST}")
    parser.add_argument("--literals", type=Path, help="default: the literals manifest beside --manifest")
    parser.add_argument(
        "--all", action="store_true", help="print every read, marked covered, uncovered or ignored (git-discovery)"
    )
    parser.add_argument("member", help="the member's basename, e.g. test_portable_mtime.sh")
    args = parser.parse_args(argv)
    infra = args.infra_dir.resolve()
    manifest = args.manifest or infra / CLOSURES_MANIFEST
    if not (infra / args.member).is_file():
        print(f"skip_closure_trace: no member {args.member} in {infra}", file=sys.stderr)
        return 2
    if not manifest.is_file() or args.member not in read_rows(manifest):
        print(f"skip_closure_trace: {args.member} has no row in {manifest}", file=sys.stderr)
        return 2
    if not strace_usable():
        print("skip_closure_trace: strace is not usable on this host", file=sys.stderr)
        return 2
    closure = closures(infra, manifest, args.literals)[args.member]
    repo = Repo.of(infra)
    toplevel = Path(os.path.realpath(repo.toplevel))
    with tempfile.TemporaryDirectory(prefix="skip-closure-trace-") as tmp:
        log = Path(tmp) / "strace.log"
        rc = _trace(infra, args.member, toplevel, log)
        with log.open(errors="replace") as lines:
            reads = parse_reads(lines, str(toplevel), repo.tracked, repo.dirs, _git_dirs(infra))
    print(f"skip_closure_trace: {args.member} exited {rc}", file=sys.stderr)
    missed = uncovered(reads, closure)
    if args.all:
        missing = set(missed)
        for read in reads:
            mark = "uncovered" if read in missing else "ignored" if read.kind == "git-discovery" else "covered"
            print(f"{mark} {read.kind} {read.path}")
    else:
        for read in missed:
            print(f"{read.kind} {read.path}")
    return 1 if missed else 0


if __name__ == "__main__":
    sys.exit(main())
