#!/usr/bin/env python3
"""Real ELF stubs for the OCCT closure guard's tests (task #7440).

scripts/occt_closure.py walks a library's resolved NEEDED closure with bare
`ldd`, so its fixtures must be real ELF files the loader can resolve: an
empty file is "not a dynamic executable". Each stub is compiled with `cc`
from a one-line C source written beside it, and every dependent carries
RUNPATH `$ORIGIN`, so a fixture directory resolves on its own under bare
`ldd`.

`healthy_preflight_env` builds the other rows' fixtures for running
scripts/check-manifold-deps.sh end to end. Its manifold-prebuilt and tbb-pin
arms have no override seam and read the live /opt/reify-deps, the same
documented caveat as tests/infra/test_occt_deps_preflight.sh.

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
import re
import shutil
import subprocess
import sys
import tomllib

GMSH_VERSION = "4.15.2"
GMSH_SONAME = "libgmsh.so.4.15"

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
NATIVE_DEPS_TABLE = os.path.join(ROOT, "crates", "reify-build-utils", "native-deps.toml")
PREFLIGHT = os.path.join(ROOT, "scripts", "check-manifold-deps.sh")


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


def native_deps_rows():
    """crates/reify-build-utils/native-deps.toml, decoded."""
    with open(NATIVE_DEPS_TABLE, "rb") as handle:
        return tomllib.load(handle)


def accepted_occt_soname():
    """The first entry of check-manifold-deps.sh's OCCT_ACCEPTED_SONAMES."""
    with open(PREFLIGHT, encoding="utf-8") as handle:
        text = handle.read()
    match = re.search(r"^OCCT_ACCEPTED_SONAMES=\(([^)]*)\)", text, re.MULTILINE)
    if match is None or not match.group(1).split():
        raise FixtureError("no OCCT_ACCEPTED_SONAMES=(...) assignment in " + PREFLIGHT)
    return match.group(1).split()[0]


def _touch(path):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8"):
        pass


def _chain(directory, sentinel, version, leaf):
    """<sentinel> -> <sentinel>.<version> -> <sentinel>.<version>.<leaf>"""
    os.makedirs(directory, exist_ok=True)
    real = "{}.{}.{}".format(sentinel, version, leaf)
    _touch(os.path.join(directory, real))
    _symlink(real, os.path.join(directory, "{}.{}".format(sentinel, version)))
    _symlink("{}.{}".format(sentinel, version), os.path.join(directory, sentinel))


def healthy_preflight_env(tmp, gmsh_lib_dir):
    """Env overrides under which every check-manifold-deps.sh row arm passes,
    with GMSH_LIB_DIR at `gmsh_lib_dir`, so the closure arm walks that libgmsh.

    OCCT: the Debian two-hop chain at the guard's first accepted SONAME, every
    xde_toolkits member, and the include sentinel. OpenVDB: its live chain
    libopenvdb.so -> .13.0 -> .13.0.0 and its nested include sentinel. Gmsh:
    the include sentinel. Sentinels, env names and toolkits come from
    native-deps.toml, never restated here."""
    rows = native_deps_rows()
    occt, gmsh, openvdb = rows["occt"], rows["gmsh"], rows["openvdb"]
    accepted = accepted_occt_soname()

    occt_lib = os.path.join(tmp, "preflight-occt-lib")
    _chain(occt_lib, occt["lib_sentinel"], accepted, "1")
    for toolkit in occt.get("xde_toolkits", []):
        name = "lib{}.so.{}".format(toolkit, accepted)
        _touch(os.path.join(occt_lib, name + ".1"))
        _symlink(name + ".1", os.path.join(occt_lib, name))
    occt_inc = os.path.join(tmp, "preflight-occt-include")
    _touch(os.path.join(occt_inc, occt["include_sentinel"]))

    gmsh_inc = os.path.join(tmp, "preflight-gmsh-include")
    _touch(os.path.join(gmsh_inc, gmsh["include_sentinel"]))

    openvdb_lib = os.path.join(tmp, "preflight-openvdb-lib")
    _chain(openvdb_lib, openvdb["lib_sentinel"], "13.0", "0")
    openvdb_inc = os.path.join(tmp, "preflight-openvdb-include")
    _touch(os.path.join(openvdb_inc, openvdb["include_sentinel"]))

    return {
        occt["lib_env"]: occt_lib,
        occt["include_env"]: occt_inc,
        gmsh["lib_env"]: gmsh_lib_dir,
        gmsh["include_env"]: gmsh_inc,
        openvdb["lib_env"]: openvdb_lib,
        openvdb["include_env"]: openvdb_inc,
    }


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
