#!/usr/bin/env python3
"""Walk an ELF's resolved NEEDED closure and hold its OCCT copies to the
interim split (task #7440).

WHAT IT WALKS. `ldd <elf>` run BARE: LD_LIBRARY_PATH, LD_PRELOAD and LD_AUDIT
are removed from its environment, so the answer is the closure a bare launch
gets from RUNPATH, $ORIGIN and ld.so.cache, whatever the caller's shell holds.
Only `libTKernel.so.*` lines are read: every OCCT toolkit depends on TKernel,
so one libTKernel per OCCT copy in the closure. A copy's version is the suffix
of the real file its resolved path names (libTKernel.so.7.8.1,
libTKernel.so.7.9.3).

THE INTERIM RULE. The reify process maps two OCCT builds: system OCCT through
reify's own NEEDED entries, and the deps tree's OCCT through libgmsh
(docs/notes/occt-dual-load.md). Until that split is removed, it is held
exactly:
  * gmsh-lib ELF: libgmsh's closure holds exactly one OCCT copy, at exactly
    INTERIM_GMSH_OCCT. check-manifold-deps.sh runs this before any compile.
  * binary ELF --linked VER: the closure's set of OCCT major.minor equals
    {major.minor(VER), major.minor(INTERIM_GMSH_OCCT)}, one copy each, and the
    copy at the pin's major.minor is exactly INTERIM_GMSH_OCCT unless that is
    also the linked side's. VER is reify_kernel_occt::occt_soname(), passed by
    the rpath_smoke tests of the workspace binaries after the build.
The system side is never restated here: before the build it is
check-manifold-deps.sh's OCCT_ACCEPTED_SONAMES, after it the linked SONAME.

WHAT CHANGES THE RULE. B1 (#8269) moves reify onto the deps tree's OCCT, so
linked and pin share a major.minor and the binary rule collapses to "exactly
one OCCT" by data alone. The switch (#10551) replaces the interim form with a
per-binary one.

EXIT CONTRACT. 0: the rule holds; one record line on stdout. 1: the rule is
broken; each problem on stderr names expected and found and every copy's path.
2: the closure could not be walked (ldd failed, a NEEDED libTKernel is not
found, an unrecognised libTKernel line); the reason on stderr.

`pinned` prints INTERIM_GMSH_OCCT, so tests derive the pin instead of
restating it. Stdlib only; callers run it as `python3 -I`.
"""

import argparse
import os
import re
import subprocess
import sys
from dataclasses import dataclass

# The EXACT OCCT that conda's gmsh 4.15.2 bundles into /opt/reify-deps/lib.
# This file's one pin: widening it is a reviewed one-line diff, after
# re-validating the dual-load process against the new copy.
INTERIM_GMSH_OCCT = "7.9.3"

TKERNEL_PREFIX = "libTKernel.so."

# Loader variables that would make ldd answer for this shell, not a bare launch.
LOADER_ENV = ("LD_LIBRARY_PATH", "LD_PRELOAD", "LD_AUDIT")

_RESOLVED = re.compile(r"^(?P<path>\S.*?) \(0x[0-9a-fA-F]+\)$")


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
    if len(copies) == 1 and copies[0].version == INTERIM_GMSH_OCCT:
        return []
    return [
        "libgmsh's closure must map exactly OCCT {} (the interim gmsh pin, "
        "scripts/occt_closure.py INTERIM_GMSH_OCCT); found {}".format(
            INTERIM_GMSH_OCCT, _found(copies)
        )
    ]


def binary_problems(copies, linked):
    """A workspace binary maps exactly {linked, pin} at major.minor."""
    problems = []
    pin_mm = major_minor(INTERIM_GMSH_OCCT)
    expected = sorted({major_minor(linked), pin_mm})
    found = sorted({major_minor(c.version) for c in copies})
    if found != expected or len(copies) != len(found):
        problems.append(
            "the OCCT closure must be exactly major.minor {{{}}} (linked {}, gmsh pin {}), "
            "one copy each; found {{{}}}: {}".format(
                ", ".join(expected),
                linked,
                INTERIM_GMSH_OCCT,
                ", ".join(found),
                _found(copies),
            )
        )
    if pin_mm != major_minor(linked):
        for copy in copies:
            if major_minor(copy.version) == pin_mm and copy.version != INTERIM_GMSH_OCCT:
                problems.append(
                    "the gmsh-side OCCT must be exactly {} (the interim gmsh pin); "
                    "found {}".format(INTERIM_GMSH_OCCT, copy.describe())
                )
    return problems


def _report(elf, copies, problems, record):
    if problems:
        for problem in problems:
            print("occt_closure: {}: {}".format(elf, problem), file=sys.stderr)
        return 1
    print(record)
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Hold an ELF's OCCT closure to the interim split (task #7440)."
    )
    sub = parser.add_subparsers(dest="command", required=True)
    gmsh = sub.add_parser("gmsh-lib", help="libgmsh maps exactly the pinned OCCT")
    gmsh.add_argument("elf")
    binary = sub.add_parser("binary", help="a workspace binary maps exactly {linked, pin}")
    binary.add_argument("elf")
    binary.add_argument("--linked", required=True, help="the SONAME version the build links")
    sub.add_parser("pinned", help="print the interim gmsh OCCT pin")
    args = parser.parse_args(argv)

    if args.command == "pinned":
        print(INTERIM_GMSH_OCCT)
        return 0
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
            "libgmsh {} maps {} (the interim gmsh pin {})".format(
                args.elf, _found(copies), INTERIM_GMSH_OCCT
            ),
        )
    return _report(
        args.elf,
        copies,
        binary_problems(copies, args.linked),
        "{} maps {} (linked {}, interim gmsh pin {})".format(
            args.elf, _found(copies), args.linked, INTERIM_GMSH_OCCT
        ),
    )


if __name__ == "__main__":
    sys.exit(main())
