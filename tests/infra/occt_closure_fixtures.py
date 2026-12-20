#!/usr/bin/env python3
"""Real ELF stubs for the OCCT closure guard's tests (task #7440).

scripts/occt_closure.py walks a library's resolved NEEDED closure with bare
`ldd`, so its fixtures must be real ELF files the loader can resolve: an
empty file is "not a dynamic executable". Each stub is compiled with `cc`
from a one-line C source written beside it, and every dependent carries
RUNPATH `$ORIGIN`, so a fixture directory resolves on its own under bare
`ldd`.

Two consumers share this one builder: tests/infra/test_occt_closure_guard.py
imports it, and tests/infra/test_occt_deps_preflight.sh drives its CLI:

    python3 -I tests/infra/occt_closure_fixtures.py gmsh-lib <dir> {conda,plain} <occt-version>...

which builds a libgmsh needing one OCCT copy per version into <dir> and prints
<dir>.

A missing `cc` is a FixtureError, which FAILS the calling test: a fixture that
cannot be built must never read as a pass (the #10001 precedent). The file is
not named test_*, so neither runner discovers it as a test.
"""

import argparse
import os
import shutil
import subprocess
import sys

GMSH_VERSION = "4.15.2"
GMSH_SONAME = "libgmsh.so.4.15"


class FixtureError(RuntimeError):
    """A fixture could not be built; the calling test must fail."""


def _cc():
    cc = shutil.which("cc")
    if cc is None:
        raise FixtureError(
            "cc is not on PATH: the OCCT closure fixtures are real ELF stubs "
            "and cannot be built without it (a missing cc fails, never skips)"
        )
    return cc


def _major_minor(version):
    return ".".join(version.split(".")[:2])


def _compile(path, source, soname=None, needed_paths=(), runpath="$ORIGIN", shared=True):
    """Compile `source` into the ELF `path`, NEEDing every `needed_paths` entry."""
    directory = os.path.dirname(os.path.abspath(path))
    os.makedirs(directory, exist_ok=True)
    src = os.path.join(directory, "." + os.path.basename(path) + ".c")
    with open(src, "w", encoding="utf-8") as handle:
        handle.write(source)
    cmd = [_cc(), "-fPIC", "-o", path, src]
    if shared:
        cmd.insert(1, "-shared")
    if soname:
        cmd.append("-Wl,-soname," + soname)
    cmd.append("-Wl,--no-as-needed")
    cmd.extend(os.path.abspath(p) for p in needed_paths)
    if runpath:
        cmd.append("-Wl,--enable-new-dtags,-rpath," + runpath)
    result = subprocess.run(cmd, capture_output=True, text=True, check=False)
    os.unlink(src)
    if result.returncode != 0:
        raise FixtureError(
            "building fixture {} failed (exit {}): {}\n{}".format(
                path, result.returncode, " ".join(cmd), result.stderr
            )
        )
    return path


def _symlink(target, link):
    if os.path.lexists(link):
        if os.path.islink(link) and os.readlink(link) == target:
            return
        raise FixtureError("{} already exists and is not a link to {}".format(link, target))
    os.symlink(target, link)


def elf_lib(path, soname, needed_paths=(), runpath="$ORIGIN"):
    """A shared library at `path` with SONAME `soname`, NEEDing `needed_paths`."""
    stem = "".join(c if c.isalnum() else "_" for c in os.path.basename(path))
    return _compile(
        path,
        "int reify_closure_fixture_{}(void) {{ return 0; }}\n".format(stem),
        soname=soname,
        needed_paths=needed_paths,
        runpath=runpath,
    )


def occt_copy(directory, version):
    """libTKernel.so.<version> with SONAME libTKernel.so.<major.minor>, plus
    that SONAME's symlink. Returns the SONAME."""
    soname = "libTKernel.so." + _major_minor(version)
    real = "libTKernel.so." + version
    elf_lib(os.path.join(directory, real), soname)
    if soname != real:
        _symlink(real, os.path.join(directory, soname))
    return soname


def occt_copy_path(directory, version):
    """The real file `occt_copy(directory, version)` wrote."""
    return os.path.join(directory, "libTKernel.so." + version)


def gmsh_lib(directory, occt_versions, layout):
    """A libgmsh.so in `directory` NEEDing one OCCT copy per version.

    layout "conda": libgmsh.so -> libgmsh.so.4.15.2 (SONAME libgmsh.so.4.15,
    with that SONAME's symlink too), as /opt/reify-deps/lib ships it.
    layout "plain": libgmsh.so is a regular-file ELF.
    Returns `directory`."""
    os.makedirs(directory, exist_ok=True)
    for version in occt_versions:
        occt_copy(directory, version)
    needed = [occt_copy_path(directory, v) for v in occt_versions]
    if layout == "conda":
        real = "libgmsh.so." + GMSH_VERSION
        elf_lib(os.path.join(directory, real), GMSH_SONAME, needed)
        _symlink(real, os.path.join(directory, GMSH_SONAME))
        _symlink(real, os.path.join(directory, "libgmsh.so"))
    elif layout == "plain":
        elf_lib(os.path.join(directory, "libgmsh.so"), "libgmsh.so", needed)
    else:
        raise FixtureError("unknown gmsh layout {!r} (conda or plain)".format(layout))
    return directory


def binary_elf(path, needed_paths=(), runpath="$ORIGIN"):
    """An executable at `path` NEEDing every `needed_paths` entry."""
    return _compile(
        path,
        "int main(void) { return 0; }\n",
        needed_paths=needed_paths,
        runpath=runpath,
        shared=False,
    )


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    gmsh = sub.add_parser("gmsh-lib", help="build a libgmsh fixture dir and print it")
    gmsh.add_argument("directory")
    gmsh.add_argument("layout", choices=["conda", "plain"])
    gmsh.add_argument("occt_versions", nargs="*")
    args = parser.parse_args(argv)
    try:
        print(gmsh_lib(args.directory, args.occt_versions, args.layout))
    except FixtureError as err:
        print("occt_closure_fixtures: {}".format(err), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
