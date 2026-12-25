#!/usr/bin/env python3
"""Walk an ELF's resolved NEEDED closure and hold it to ONE OCCT (tasks
#7440, #8269).

WHAT IT WALKS. `ldd <elf>` run BARE: LD_LIBRARY_PATH, LD_PRELOAD and LD_AUDIT
are removed from its environment, so the answer is the closure a bare launch
gets from RUNPATH, $ORIGIN and ld.so.cache, whatever the caller's shell holds.
Only `libTKernel.so.*` lines are read: every OCCT toolkit depends on TKernel,
so one libTKernel per OCCT copy in the closure. A copy's version is the suffix
of the real file its resolved path names (libTKernel.so.8.0.2).

THE RULE. The reify process maps exactly one OCCT: the deps tree's build
(/opt/reify-deps, pinned in environment.yml and environment.linux-64.lock),
which reify-kernel-occt links directly and libgmsh loads too
(docs/notes/occt-dual-load.md records the 7.8/7.9 split #8269 removed):
  * gmsh-lib ELF: libgmsh's closure holds exactly one OCCT copy, at exactly
    PROCESS_OCCT. check-manifold-deps.sh runs this before any compile.
  * binary ELF --linked VER: the closure holds exactly one OCCT copy; that
    copy is exactly PROCESS_OCCT; and major.minor(VER) is the pin's. VER is
    reify_kernel_occt::occt_soname(), passed by the rpath_smoke tests of the
    workspace binaries after the build. A second copy (the old system 7.8
    beside gmsh's 7.9.3) and a linked SONAME off the pin are each a problem.
Before the build, the linked side is check-manifold-deps.sh's
OCCT_ACCEPTED_SONAMES; tests/infra/test_occt_deps_preflight.sh holds that,
environment.yml, the lock and PROCESS_OCCT to one version.

WHAT CHANGES THE RULE. A gmsh worker binary that links no OCCT of its own
makes the rule one OCCT per PROCESS rather than per workspace binary. An OCCT
bump (#12857 moved 7.9.3 to 8.0.2) is a coordinated change of PROCESS_OCCT,
the accepted SONAMEs, environment.yml and the lock, after re-validating the
kernel.

EXIT CONTRACT. 0: the rule holds; one record line on stdout. 1: the rule is
broken; each problem on stderr names expected and found and every copy's path.
2: the closure could not be walked (ldd failed, a NEEDED libTKernel is not
found, an unrecognised libTKernel line); the reason on stderr.

`pinned` prints PROCESS_OCCT, so tests derive the pin instead of restating
it. `lock-version <pkg>` prints the version environment.linux-64.lock pins for
one conda package, read from its URL's `<name>-<version>-<build>` file name;
comment lines and lookalike names (`libocct-…` for occt) do not count, and a
package the lock holds zero or several times is exit 2. It is the lock reader
scripts/setup-dev.sh's deps detection uses (#12857). Stdlib only; callers run
it as `python3 -I`.
"""

import argparse
import os
import re
import subprocess
import sys
from dataclasses import dataclass

# The EXACT OCCT the deps tree ships into /opt/reify-deps/lib: the one OCCT
# reify-kernel-occt links and conda's gmsh 4.15.2 loads. This file's one pin:
# moving it is a reviewed change, after re-validating the kernel against the
# new copy, made together with environment.yml, environment.linux-64.lock and
# check-manifold-deps.sh's OCCT_ACCEPTED_SONAMES.
PROCESS_OCCT = "8.0.2"

TKERNEL_PREFIX = "libTKernel.so."

# Loader variables that would make ldd answer for this shell, not a bare launch.
LOADER_ENV = ("LD_LIBRARY_PATH", "LD_PRELOAD", "LD_AUDIT")

_RESOLVED = re.compile(r"^(?P<path>\S.*?) \(0x[0-9a-fA-F]+\)$")

# The committed explicit lock setup-dev.sh creates /opt/reify-deps from.
DEFAULT_LOCK = os.path.join(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "environment.linux-64.lock"
)

# A conda package file name ends in one of these; what precedes it is
# `<name>-<version>-<build>`, where only <name> may contain a `-`.
_CONDA_SUFFIXES = (".conda", ".tar.bz2")


class WalkError(RuntimeError):
    """The closure could not be walked; exit 2."""


@dataclass(frozen=True)
class OcctCopy:
    """One libTKernel in the closure."""

    soname: str
    resolved_path: str
    version: str

    @property
    def real_path(self):
        return os.path.realpath(self.resolved_path)

    def describe(self):
        return "OCCT {} at {}".format(self.version, self.real_path)


def major_minor(version):
    """The first two dot segments: check-manifold-deps.sh's occt_majmin."""
    return ".".join(version.split(".")[:2])


def bare_ldd(elf):
    """`ldd <elf>` with the loader variables removed from its environment."""
    env = {k: v for k, v in os.environ.items() if k not in LOADER_ENV}
    try:
        result = subprocess.run(
            ["ldd", elf], capture_output=True, text=True, env=env, check=False
        )
    except OSError as err:
        raise WalkError("cannot run ldd on {}: {}".format(elf, err)) from err
    if result.returncode != 0:
        raise WalkError(
            "ldd {} exited {}:\n{}{}".format(elf, result.returncode, result.stdout, result.stderr)
        )
    return result.stdout


def _copy_version(soname, resolved_path):
    name = os.path.basename(os.path.realpath(resolved_path))
    if not name.startswith(TKERNEL_PREFIX):
        raise WalkError(
            "{} resolves to {}, which is not a libTKernel.so.<version> file".format(
                soname, os.path.realpath(resolved_path)
            )
        )
    version = name[len(TKERNEL_PREFIX):]
    if not re.fullmatch(r"\d+\.\d+(\.\d+)?", version):
        raise WalkError(
            "{} resolves to {}, whose name carries no OCCT version".format(
                soname, os.path.realpath(resolved_path)
            )
        )
    return version


def occt_copies(ldd_text):
    """Every libTKernel copy `ldd_text` resolves, in ldd's order."""
    copies = []
    for raw in ldd_text.splitlines():
        line = raw.strip()
        if not line.startswith(TKERNEL_PREFIX):
            continue
        soname, arrow, target = line.partition(" => ")
        if not arrow:
            raise WalkError("unrecognised libTKernel line in ldd output: {!r}".format(raw))
        if target == "not found":
            raise WalkError("{} => not found: a NEEDED libTKernel does not resolve".format(soname))
        match = _RESOLVED.match(target)
        if match is None:
            raise WalkError("unrecognised libTKernel line in ldd output: {!r}".format(raw))
        path = match.group("path")
        copies.append(OcctCopy(soname, path, _copy_version(soname, path)))
    return copies


def _found(copies):
    return "; ".join(c.describe() for c in copies) if copies else "none"


def gmsh_lib_problems(copies):
    """libgmsh must bring exactly one OCCT, at exactly the pin."""
    if len(copies) == 1 and copies[0].version == PROCESS_OCCT:
        return []
    return [
        "libgmsh's closure must map exactly OCCT {} (the process OCCT pin, "
        "scripts/occt_closure.py PROCESS_OCCT); found {}".format(
            PROCESS_OCCT, _found(copies)
        )
    ]


def binary_problems(copies, linked):
    """A workspace binary maps exactly one OCCT, the pin, linked at its
    major.minor."""
    problems = []
    if len(copies) != 1:
        problems.append(
            "the OCCT closure must hold exactly one OCCT copy (OCCT {}, the process "
            "OCCT pin); found {}: {}".format(PROCESS_OCCT, len(copies), _found(copies))
        )
    off_pin = [c for c in copies if c.version != PROCESS_OCCT]
    if off_pin:
        problems.append(
            "every OCCT copy must be exactly {} (the process OCCT pin, "
            "scripts/occt_closure.py PROCESS_OCCT); found {}".format(
                PROCESS_OCCT, _found(off_pin)
            )
        )
    if major_minor(linked) != major_minor(PROCESS_OCCT):
        problems.append(
            "the linked OCCT SONAME must be at major.minor {} (the process OCCT pin {}); "
            "linked {}; the closure maps {}".format(
                major_minor(PROCESS_OCCT), PROCESS_OCCT, linked, _found(copies)
            )
        )
    return problems


def lock_versions(lock_text, pkg):
    """Every version the explicit lock text pins for conda package `pkg`."""
    versions = []
    for raw in lock_text.splitlines():
        line = raw.strip()
        if not line or line.startswith(("#", "@")):
            continue
        filename = line.split("#", 1)[0].rsplit("/", 1)[-1]
        for suffix in _CONDA_SUFFIXES:
            if filename.endswith(suffix):
                filename = filename[: -len(suffix)]
                break
        else:
            continue
        parts = filename.rsplit("-", 2)
        if len(parts) == 3 and parts[0] == pkg:
            versions.append(parts[1])
    return versions


def _lock_version(pkg, lock):
    try:
        with open(lock, encoding="utf-8") as handle:
            text = handle.read()
    except OSError as err:
        print("occt_closure: lock-version: cannot read {}: {}".format(lock, err), file=sys.stderr)
        return 2
    versions = lock_versions(text, pkg)
    if len(versions) != 1:
        print(
            "occt_closure: lock-version: {} pins {} '{}' package(s), expected exactly one: {}".format(
                lock, len(versions), pkg, ", ".join(versions) or "none"
            ),
            file=sys.stderr,
        )
        return 2
    print(versions[0])
    return 0


def _report(elf, copies, problems, record):
    if problems:
        for problem in problems:
            print("occt_closure: {}: {}".format(elf, problem), file=sys.stderr)
        return 1
    print(record)
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Hold an ELF's OCCT closure to one OCCT (tasks #7440, #8269)."
    )
    sub = parser.add_subparsers(dest="command", required=True)
    gmsh = sub.add_parser("gmsh-lib", help="libgmsh maps exactly the pinned OCCT")
    gmsh.add_argument("elf")
    binary = sub.add_parser("binary", help="a workspace binary maps exactly one OCCT, the pin")
    binary.add_argument("elf")
    binary.add_argument("--linked", required=True, help="the SONAME version the build links")
    sub.add_parser("pinned", help="print the process OCCT pin")
    lock = sub.add_parser("lock-version", help="print the version the deps lock pins for a package")
    lock.add_argument("pkg")
    lock.add_argument("--lock", default=DEFAULT_LOCK, help="the explicit lock (default: the repo's)")
    args = parser.parse_args(argv)

    if args.command == "pinned":
        print(PROCESS_OCCT)
        return 0
    if args.command == "lock-version":
        return _lock_version(args.pkg, args.lock)
    try:
        copies = occt_copies(bare_ldd(args.elf))
    except WalkError as err:
        print("occt_closure: {}: {}".format(args.elf, err), file=sys.stderr)
        return 2
    if args.command == "gmsh-lib":
        return _report(
            args.elf,
            copies,
            gmsh_lib_problems(copies),
            "libgmsh {} maps {} (the process OCCT pin {})".format(
                args.elf, _found(copies), PROCESS_OCCT
            ),
        )
    return _report(
        args.elf,
        copies,
        binary_problems(copies, args.linked),
        "{} maps {} (linked {}, the process OCCT pin {})".format(
            args.elf, _found(copies), args.linked, PROCESS_OCCT
        ),
    )


if __name__ == "__main__":
    sys.exit(main())
