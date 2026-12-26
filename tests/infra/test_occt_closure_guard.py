#!/usr/bin/env python3
"""The OCCT closure guard, scripts/occt_closure.py (tasks #7440, #8269).

The reify process maps exactly one OCCT: the deps tree's build, which
reify-kernel-occt links directly and libgmsh loads too. scripts/occt_closure.py
walks a resolved NEEDED closure with bare `ldd` and holds it to that rule:
libgmsh brings exactly the pinned OCCT, and a workspace binary's closure holds
exactly one OCCT copy, at exactly the pin, linked at the pin's major.minor.

Every fixture is a real ELF stub built by tests/infra/occt_closure_fixtures.py,
and the pin is read from the walker's own `pinned` subcommand, never restated
here. stdlib unittest only: the gate's /usr/bin/python3 has no pytest.
"""

import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
TOOL_PATH = os.path.join(ROOT, "scripts", "occt_closure.py")
FIXTURES_PATH = os.path.join(HERE, "occt_closure_fixtures.py")


def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise ImportError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    # Register before exec: @dataclass resolves a field's type through
    # sys.modules[cls.__module__], which is None for an unregistered module.
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


oc = _load("occt_closure", TOOL_PATH)
fx = _load("occt_closure_fixtures", FIXTURES_PATH)


def run_walker(*args, env=None):
    """Run the walker's CLI the way its callers do: `python3 -I`."""
    return subprocess.run(
        [sys.executable, "-I", TOOL_PATH, *args],
        capture_output=True,
        text=True,
        env=env,
        check=False,
    )


# The walker's own major.minor projection, so the test spells it nowhere else.
major_minor = oc.major_minor

PIN = run_walker("pinned").stdout.strip()
PIN_MAJMIN = major_minor(PIN)
# A patch release at the pin's major.minor that is not the pin.
PIN_SIBLING = PIN_MAJMIN + ".99"
# The system OCCT reify linked before #8269 (now the negative case), and a
# version that is neither: the release after the pin's major, so it stays off
# the pin's major.minor whatever the pin moves to.
LINKED_FULL = "7.8.1"
LINKED = major_minor(LINKED_FULL)
_PIN_MAJOR = PIN.split(".")[0]
FOREIGN = f"{int(_PIN_MAJOR) + 1}.0.1" if _PIN_MAJOR.isdigit() else "0.0.1"


class FixtureDirTestCase(unittest.TestCase):
    def setUp(self):
        self.tmp = os.path.realpath(tempfile.mkdtemp(prefix="reify-occt-closure-"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)

    def path(self, *parts):
        return os.path.join(self.tmp, *parts)

    def assert_walker(self, result, code, stdout=(), stderr=()):
        detail = f"exit {result.returncode}\n--- stdout ---\n{result.stdout}\n--- stderr ---\n{result.stderr}"
        self.assertEqual(result.returncode, code, detail)
        for needle in stdout:
            self.assertIn(needle, result.stdout, detail)
        for needle in stderr:
            self.assertIn(needle, result.stderr, detail)


class PinnedTest(unittest.TestCase):
    def test_pinned_prints_the_one_process_pin(self):
        result = run_walker("pinned")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(PIN, "the walker's `pinned` printed nothing")
        self.assertEqual(PIN, oc.PROCESS_OCCT)
        self.assertEqual(len(PIN.split(".")), 3, f"the pin {PIN!r} must be exact (x.y.z)")
        self.assertNotEqual(PIN_MAJMIN, LINKED, "the old system OCCT must be off the pin")
        self.assertNotEqual(major_minor(FOREIGN), PIN_MAJMIN)


# A lock in the shape `micromamba env export --explicit` writes. The comment
# line names an occt package URL that must not count, and libocct-extra ends in
# occt without being it.
LOCK_TEXT = (
    "# a header comment naming https://x/linux-64/occt-9.9.9-h0_0.conda\n"
    "# platform: linux-64\n"
    "@EXPLICIT\n"
    "https://conda.anaconda.org/conda-forge/linux-64/occt-8.0.2-all_h8c344e9_201.conda#0a1b\n"
    "https://conda.anaconda.org/conda-forge/linux-64/gmsh-4.15.2-hc0d6055_13.conda#2c3d\n"
    "https://conda.anaconda.org/conda-forge/linux-64/libocct-extra-1.2.3-h0_0.conda#4e5f\n"
    "https://conda.anaconda.org/conda-forge/linux-64/tbb-2023.2.0-h1_0.tar.bz2#6a7b\n"
)


class LockVersionTest(FixtureDirTestCase):
    """`lock-version <pkg>`: the one reader of environment.linux-64.lock's
    package versions that scripts/setup-dev.sh's deps detection uses."""

    def write_lock(self, text):
        path = self.path("environment.linux-64.lock")
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        return path

    def lock_version(self, pkg, text=LOCK_TEXT):
        return run_walker("lock-version", pkg, "--lock", self.write_lock(text))

    def test_prints_the_named_packages_version_alone(self):
        for pkg, version in (("occt", "8.0.2"), ("gmsh", "4.15.2"), ("tbb", "2023.2.0")):
            with self.subTest(pkg=pkg):
                result = self.lock_version(pkg)
                self.assert_walker(result, 0)
                self.assertEqual(result.stdout, version + "\n")

    def test_comment_lines_and_lookalike_names_do_not_count(self):
        result = self.lock_version("occt")
        self.assert_walker(result, 0)
        self.assertNotIn("9.9.9", result.stdout)
        self.assertNotIn("1.2.3", result.stdout)

    def test_a_package_the_lock_lacks_is_exit_2_naming_it(self):
        result = self.lock_version("openvdb")
        self.assert_walker(result, 2, stderr=("openvdb", "environment.linux-64.lock"))
        self.assertEqual(result.stdout, "")

    def test_two_packages_of_one_name_are_exit_2_naming_both(self):
        text = LOCK_TEXT + (
            "https://conda.anaconda.org/conda-forge/linux-64/occt-7.9.3-h1_0.conda#8c9d\n"
        )
        result = self.lock_version("occt", text)
        self.assert_walker(result, 2, stderr=("occt", "8.0.2", "7.9.3"))
        self.assertEqual(result.stdout, "")

    def test_an_unreadable_lock_is_exit_2(self):
        result = run_walker("lock-version", "occt", "--lock", self.path("absent.lock"))
        self.assert_walker(result, 2, stderr=("absent.lock",))

    def test_default_lock_is_the_repo_roots(self):
        result = run_walker("lock-version", "occt")
        self.assert_walker(result, 0)
        self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)


class OcctCopiesParseTest(unittest.TestCase):
    def test_reads_only_libtkernel_lines(self):
        text = (
            "\tlinux-vdso.so.1 (0x00007cdc35b03000)\n"
            "\tlibgmsh.so.4.15 => /opt/reify-deps/lib/libgmsh.so.4.15 (0x00007cdc32600000)\n"
            "\tlibTKernel.so.7.8 => /usr/lib/x86_64-linux-gnu/libTKernel.so.7.8 (0x00007cdc32434000)\n"
            "\tlibTKBool.so.7.8 => /lib/x86_64-linux-gnu/libTKBool.so.7.8 (0x00007cdc2b800000)\n"
            "\t/lib64/ld-linux-x86-64.so.2 (0x00007cdc35b05000)\n"
        )
        copies = oc.occt_copies(text)
        self.assertEqual([c.soname for c in copies], ["libTKernel.so.7.8"])
        self.assertEqual(copies[0].resolved_path, "/usr/lib/x86_64-linux-gnu/libTKernel.so.7.8")

    def test_not_found_libtkernel_is_a_walk_error_naming_the_soname(self):
        with self.assertRaises(oc.WalkError) as caught:
            oc.occt_copies("\tlibTKernel.so.7.9 => not found\n")
        self.assertIn("libTKernel.so.7.9", str(caught.exception))

    def test_unrecognised_libtkernel_line_is_a_walk_error(self):
        with self.assertRaises(oc.WalkError):
            oc.occt_copies("\tlibTKernel.so.7.9 something unexpected\n")


class GmshLibTest(FixtureDirTestCase):
    def libgmsh(self, versions, layout="conda", name="g"):
        return os.path.join(fx.gmsh_lib(self.path(name), versions, layout), "libgmsh.so")

    def test_one_copy_at_the_pin_passes(self):
        for layout in ("conda", "plain"):
            with self.subTest(layout=layout):
                lib = self.libgmsh([PIN], layout, name=layout)
                self.assert_walker(
                    run_walker("gmsh-lib", lib),
                    0,
                    stdout=[PIN, fx.occt_copy_path(self.path(layout), PIN)],
                )

    def test_a_single_foreign_copy_fails_naming_expected_and_found(self):
        lib = self.libgmsh([FOREIGN])
        self.assert_walker(
            run_walker("gmsh-lib", lib),
            1,
            stderr=[PIN, FOREIGN, fx.occt_copy_path(self.path("g"), FOREIGN)],
        )

    def test_two_copies_fail_naming_both(self):
        lib = self.libgmsh([PIN, LINKED_FULL])
        self.assert_walker(run_walker("gmsh-lib", lib), 1, stderr=[PIN, LINKED_FULL])

    def test_no_copy_fails_naming_none(self):
        lib = self.libgmsh([])
        self.assert_walker(run_walker("gmsh-lib", lib), 1, stderr=[PIN, "none"])

    def test_a_needed_copy_deleted_after_linking_is_a_walk_error(self):
        lib = self.libgmsh([PIN])
        os.unlink(fx.occt_copy_path(self.path("g"), PIN))
        os.unlink(self.path("g", "libTKernel.so." + PIN_MAJMIN))
        self.assert_walker(
            run_walker("gmsh-lib", lib), 2, stderr=["libTKernel.so." + PIN_MAJMIN]
        )

    def test_a_non_elf_file_is_a_walk_error(self):
        lib = self.path("libgmsh.so")
        with open(lib, "w", encoding="utf-8") as handle:
            handle.write("not an ELF file\n")
        self.assert_walker(run_walker("gmsh-lib", lib), 2, stderr=[lib])

    def test_ambient_loader_env_does_not_change_the_answer(self):
        lib = self.libgmsh([PIN])
        decoy = self.path("decoy")
        fx.occt_copy(decoy, PIN_SIBLING)
        env = dict(os.environ, LD_LIBRARY_PATH=decoy)

        # Non-vacuous: a plain ldd under that env does resolve to the decoy.
        plain = subprocess.run(["ldd", lib], capture_output=True, text=True, env=env, check=False)
        self.assertIn(decoy, plain.stdout, plain.stdout + plain.stderr)

        result = run_walker("gmsh-lib", lib, env=env)
        self.assert_walker(result, 0, stdout=[PIN, fx.occt_copy_path(self.path("g"), PIN)])
        self.assertNotIn(decoy, result.stdout)


class BinaryTest(FixtureDirTestCase):
    def binary(self, occt_versions, gmsh_versions):
        """An executable NEEDing one OCCT copy per `occt_versions` plus a
        libgmsh (built in its own dir) NEEDing `gmsh_versions`, or no libgmsh
        when that is None."""
        needed = []
        for version in occt_versions:
            fx.occt_copy(self.tmp, version)
            needed.append(fx.occt_copy_path(self.tmp, version))
        runpath = "$ORIGIN"
        if gmsh_versions is not None:
            gmsh_dir = fx.gmsh_lib(self.path("gmsh"), gmsh_versions, "conda")
            needed.append(os.path.join(gmsh_dir, "libgmsh.so"))
            runpath = "$ORIGIN:" + gmsh_dir
        return fx.binary_elf(self.path("reify"), needed, runpath=runpath)

    def test_one_occt_at_the_pin_passes(self):
        # The exe and libgmsh both NEED libTKernel.so.<pin major.minor>, so the
        # loader maps that soname once and bare ldd lists one libTKernel line.
        exe = self.binary([PIN], [PIN])
        for linked in (PIN_MAJMIN, PIN):
            with self.subTest(linked=linked):
                self.assert_walker(
                    run_walker("binary", exe, "--linked", linked),
                    0,
                    stdout=[PIN, fx.occt_copy_path(self.tmp, PIN)],
                )

    def test_the_old_split_fails_naming_both_copies(self):
        exe = self.binary([LINKED_FULL], [PIN])
        self.assert_walker(
            run_walker("binary", exe, "--linked", LINKED),
            1,
            stderr=[
                LINKED_FULL,
                PIN,
                fx.occt_copy_path(self.tmp, LINKED_FULL),
                fx.occt_copy_path(self.path("gmsh"), PIN),
            ],
        )

    def test_linked_off_the_pin_fails(self):
        exe = self.binary([PIN], [PIN])
        self.assert_walker(
            run_walker("binary", exe, "--linked", LINKED), 1, stderr=[LINKED, PIN]
        )

    def test_a_third_copy_fails(self):
        exe = self.binary([PIN, FOREIGN], [PIN])
        self.assert_walker(
            run_walker("binary", exe, "--linked", PIN_MAJMIN), 1, stderr=[FOREIGN, PIN]
        )

    def test_a_pin_sibling_copy_fails_naming_both(self):
        exe = self.binary([PIN_SIBLING], [PIN_SIBLING])
        self.assert_walker(
            run_walker("binary", exe, "--linked", PIN_MAJMIN),
            1,
            stderr=[PIN, PIN_SIBLING, fx.occt_copy_path(self.tmp, PIN_SIBLING)],
        )

    def test_a_binary_with_no_occt_copy_fails(self):
        exe = self.binary([], None)
        self.assert_walker(
            run_walker("binary", exe, "--linked", PIN_MAJMIN), 1, stderr=[PIN, "none"]
        )

PREFLIGHT = os.path.join(ROOT, "scripts", "check-manifold-deps.sh")
# The closure arm's [ok] record and its failure texts; each negative case pairs
# its exit assert with one of these, so an upstream arm's exit cannot pass it.
CLOSURE_OK = "OCCT closure:"
CLOSURE_SPLIT = "OCCT closure is broken"
CLOSURE_UNWALKABLE = "cannot walk the OCCT closure of"


class PreflightClosureArmTest(FixtureDirTestCase):
    """check-manifold-deps.sh's closure arm, end to end. The manifold-prebuilt
    and tbb-pin arms read the live /opt/reify-deps (no override seam)."""

    def preflight(self, gmsh_dir):
        env = dict(os.environ)
        for name in ("LD_LIBRARY_PATH", "LD_PRELOAD"):
            env.pop(name, None)
        env.update(fx.healthy_preflight_env(self.tmp, gmsh_dir))
        return subprocess.run(
            ["bash", PREFLIGHT], capture_output=True, text=True, env=env, check=False
        )

    def assert_preflight(self, result, ok, needles):
        output = result.stdout + result.stderr
        detail = f"exit {result.returncode}\n--- stdout ---\n{result.stdout}\n--- stderr ---\n{result.stderr}"
        if ok:
            self.assertEqual(result.returncode, 0, detail)
        else:
            self.assertNotEqual(result.returncode, 0, detail)
        for needle in needles:
            self.assertIn(needle, output, detail)

    def test_libgmsh_at_the_pin_passes_with_an_ok_record(self):
        gmsh_dir = fx.gmsh_lib(self.path("gmsh"), [PIN], "conda")
        result = self.preflight(gmsh_dir)
        self.assert_preflight(result, True, [])
        record = [line for line in result.stdout.splitlines() if CLOSURE_OK in line]
        self.assertTrue(record, f"no closure [ok] record:\n{result.stdout}")
        self.assertIn(PIN, record[0])

    def test_plain_regular_file_libgmsh_passes(self):
        gmsh_dir = fx.gmsh_lib(self.path("gmsh"), [PIN], "plain")
        self.assert_preflight(self.preflight(gmsh_dir), True, [CLOSURE_OK])

    def test_libgmsh_off_the_pin_fails_naming_both_and_the_lib(self):
        gmsh_dir = fx.gmsh_lib(self.path("gmsh"), [FOREIGN], "conda")
        self.assert_preflight(
            self.preflight(gmsh_dir),
            False,
            [CLOSURE_SPLIT, FOREIGN, PIN, os.path.join(gmsh_dir, "libgmsh.so")],
        )

    def test_libgmsh_with_two_copies_fails_naming_both(self):
        gmsh_dir = fx.gmsh_lib(self.path("gmsh"), [PIN, LINKED_FULL], "conda")
        self.assert_preflight(
            self.preflight(gmsh_dir), False, [CLOSURE_SPLIT, PIN, LINKED_FULL]
        )

    def test_unwalkable_libgmsh_fails_naming_the_lib(self):
        gmsh_dir = self.path("gmsh")
        os.makedirs(gmsh_dir)
        libgmsh = os.path.join(gmsh_dir, "libgmsh.so")
        with open(libgmsh, "w", encoding="utf-8"):
            pass
        self.assert_preflight(
            self.preflight(gmsh_dir), False, [CLOSURE_UNWALKABLE, libgmsh]
        )


if __name__ == "__main__":
    unittest.main()
