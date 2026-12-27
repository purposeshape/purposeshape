#!/usr/bin/env python3
"""
test_verify_build_inputs.py — reify_verify.builtinputs in process: what one
built test program was built from, read from cargo's own records of that
build (task 12928, skip-unchanged-tests β1; PRD
docs/prds/v0_6/skip-unchanged-tests.md, "The programs of a verify").

Every target tree here is synthetic and written into a tempdir in cargo
1.96's shape: fingerprint dirs `<profile>/.fingerprint/<pkg>-<16hex>/`
holding hash files and `<hashfile>.json` records, encoded dep-info written by
cargo_depinfo_fixture.encode_depinfo (independent of the codec), and
build-script `output` files under `<profile>/build/<pkg>-<16hex>/`.
tests/infra/test_test_programs_build.py reads a real cargo build the same way.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_build_inputs.sh.
"""

import itertools
import json
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(REPO_ROOT / "scripts"))

from cargo_depinfo_fixture import encode_depinfo  # noqa: E402
from reify_verify import builtinputs, programs  # noqa: E402

PACKAGE_ROOT, TARGET_ROOT = 0, 1
CANON = "/canon-spelling-never-read/ws"
PACKAGES = {"alpha": "crates/alpha", "beta": "crates/beta", "gamma": "crates/gamma"}
FIXED = ("Cargo.lock", "Cargo.toml", "rust-toolchain.toml")
FIXED_DIRS = (".cargo",)
RUN_HASHFILE = "run-build-script-build-script-build"
_numbers = itertools.count(0x1000)


class Unit:
    """One fingerprint dir as written: its name, its hash file and the fingerprint that file holds."""

    def __init__(self, package, unit_hash, hashfile, fingerprint):
        self.package = package
        self.unit_hash = unit_hash
        self.hashfile = hashfile
        self.fingerprint = fingerprint

    @property
    def dirname(self):
        return f"{self.package}-{self.unit_hash}"

    def dep_entry(self):
        return [next(_numbers), self.package.replace("-", "_"), False, self.fingerprint]


class Tree:
    """A checkout with a target dir, written in cargo 1.96's on-disk shape."""

    def __init__(self, scratch):
        self.scratch = Path(scratch)
        self.root = self.scratch / "ws"
        self.target = self.root / "target"
        self.profile = self.target / "debug"
        (self.profile / ".fingerprint").mkdir(parents=True)
        for path in (
            "Cargo.toml",
            "Cargo.lock",
            ".cargo/config.toml",
            ".cargo/run-with-occt.sh",
            "crates/alpha/Cargo.toml",
            "crates/beta/Cargo.toml",
            "crates/gamma/Cargo.toml",
        ):
            self.file(path)
        self.checkout = builtinputs.Checkout(
            root=self.root, spellings=(CANON, str(self.root)), target_dir=self.target
        )

    def file(self, rel, text=""):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def unit(self, package, hashfile, *, local, deps=(), unit_hash=None, fingerprint=None, record=None):
        unit = Unit(
            package,
            unit_hash or f"{next(_numbers):016x}",
            hashfile,
            next(_numbers) if fingerprint is None else fingerprint,
        )
        directory = self.profile / ".fingerprint" / unit.dirname
        directory.mkdir(parents=True, exist_ok=True)
        (directory / hashfile).write_text(struct.pack("<Q", unit.fingerprint).hex(), encoding="utf-8")
        body = record if record is not None else {
            "rustc": 1,
            "features": "[]",
            "deps": [dep.dep_entry() for dep in deps],
            "local": local,
            "rustflags": [],
            "config": 0,
            "compile_kind": 0,
        }
        (directory / f"{hashfile}.json").write_text(json.dumps(body), encoding="utf-8")
        return unit

    def compile(self, package, hashfile, files, *, env=(), deps=(), unit_hash=None, checksum=False,
                dep_info_bytes=None, write_dep_info=True, fingerprint=None):
        """A compile unit judged by its dep-info (local CheckDepInfo)."""
        unit_hash = unit_hash or f"{next(_numbers):016x}"
        dep_info = f"debug/.fingerprint/{package}-{unit_hash}/dep-{hashfile}"
        if write_dep_info:
            path = self.target / dep_info
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(encode_depinfo(files, env) if dep_info_bytes is None else dep_info_bytes)
        return self.unit(
            package, hashfile, unit_hash=unit_hash, deps=deps, fingerprint=fingerprint,
            local=[{"CheckDepInfo": {"dep_info": dep_info, "checksum": checksum}}],
        )

    def run(self, package, lines, *, deps=(), local=None, write_output=True):
        """A build-script run unit whose output file holds `lines`."""
        unit_hash = f"{next(_numbers):016x}"
        output = f"debug/build/{package}-{unit_hash}/output"
        if write_output:
            path = self.target / output
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("".join(f"{line}\n" for line in lines), encoding="utf-8")
        if local is None:
            local = [{"RerunIfChanged": {"output": output, "paths": []}},
                     {"RerunIfEnvChanged": {"var": "UNUSED", "val": None}}]
        return self.unit(package, RUN_HASHFILE, unit_hash=unit_hash, deps=deps, local=local)

    def index(self):
        return builtinputs.FingerprintIndex.read(self.profile)

    def inputs_of(self, unit, target, *, environ=None, extra=(), index=None):
        binary = f"target/debug/deps/{target}-{unit.unit_hash}"
        return builtinputs.program_inputs(
            binary, self.checkout, PACKAGES, index or self.index(), FIXED, FIXED_DIRS,
            environ or {}, extra_inputs=extra,
        )


class BuildInputsCase(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.tree = Tree(scratch.name)

    def inputs(self, result):
        self.assertIsInstance(result, programs.BuildInputs, getattr(result, "reason", result))
        return result

    def no_inputs(self, result, *names):
        self.assertIsInstance(result, builtinputs.NoInputs, result)
        for name in names:
            self.assertIn(name, result.reason)
        return result


class TestOwnUnit(BuildInputsCase):
    """1. The program's own unit: PACKAGE_ROOT entries join its package dir, normalised lexically."""

    def test_package_root_entries_are_repo_relative(self):
        own = self.tree.compile("alpha", "test-integration-test-common", [
            (PACKAGE_ROOT, "tests/common.rs", None),
            (PACKAGE_ROOT, "tests/../shared/x.txt", None),
            (PACKAGE_ROOT, "../beta/data/shared.txt", None),
        ])

        found = self.inputs(self.tree.inputs_of(own, "common"))

        self.assertTrue({"crates/alpha/tests/common.rs", "crates/alpha/shared/x.txt",
                         "crates/beta/data/shared.txt"} <= set(found.inputs))
        self.assertIn("crates/alpha", found.input_dirs)
        self.assertNotIn("crates/beta", found.input_dirs)


class TestAbsolutePaths(BuildInputsCase):
    """2. Absolute paths under either spelling of the checkout are repo-relative; outside stays absolute;
    anything under the target dir is dropped."""

    def test_spellings_outside_and_target(self):
        real = str(self.tree.root)
        own = self.tree.compile("alpha", "test-integration-test-common", [
            (TARGET_ROOT, f"{CANON}/crates/gamma/z.txt", None),
            (TARGET_ROOT, f"{real}/crates/gamma/../gamma/w.txt", None),
            (TARGET_ROOT, "/usr/include/outside.h", None),
            (TARGET_ROOT, "debug/build/alpha-00000000000000aa/out/gen.rs", None),
            (TARGET_ROOT, f"{CANON}/target/debug/build/alpha-00000000000000aa/out/canon.rs", None),
            (TARGET_ROOT, f"{real}/target/debug/build/alpha-00000000000000aa/out/real.rs", None),
        ])

        found = self.inputs(self.tree.inputs_of(own, "common"))

        self.assertTrue({"crates/gamma/z.txt", "crates/gamma/w.txt", "/usr/include/outside.h"} <= set(found.inputs))
        for generated in ("gen.rs", "canon.rs", "real.rs"):
            self.assertFalse([path for path in found.inputs if path.endswith(generated)], generated)
        self.assertFalse([path for path in found.inputs if path.startswith(CANON) or path.startswith(real)])


class TestLinkedUnits(BuildInputsCase):
    """3-5. Units reached through `deps` by fingerprint hash."""

    def test_a_linked_workspace_lib_contributes_its_files_and_package_dir(self):
        beta = self.tree.compile("beta", "lib-beta", [(PACKAGE_ROOT, "src/lib.rs", None)])
        own = self.tree.compile("alpha", "test-integration-test-common",
                                [(PACKAGE_ROOT, "tests/common.rs", None)], deps=[beta])

        found = self.inputs(self.tree.inputs_of(own, "common"))

        self.assertIn("crates/beta/src/lib.rs", found.inputs)
        self.assertIn("crates/beta", found.input_dirs)

    def test_only_the_build_the_dependent_names_is_read(self):
        linked = self.tree.compile("beta", "lib-beta", [(PACKAGE_ROOT, "src/lib.rs", None)])
        other = self.tree.compile("beta", "lib-beta", [
            (PACKAGE_ROOT, "src/lib.rs", None),
            (PACKAGE_ROOT, "src/extra.txt", None),
        ])
        newer = os.stat(self.tree.profile).st_mtime + 3600
        other_dir = self.tree.profile / ".fingerprint" / other.dirname
        for path in [other_dir, *other_dir.iterdir()]:
            os.utime(path, (newer, newer))
        own = self.tree.compile("alpha", "test-integration-test-common",
                                [(PACKAGE_ROOT, "tests/common.rs", None)], deps=[linked])

        found = self.inputs(self.tree.inputs_of(own, "common"))

        self.assertIn("crates/beta/src/lib.rs", found.inputs)
        self.assertNotIn("crates/beta/src/extra.txt", found.inputs)

    def test_registry_units_are_walked_but_contribute_nothing(self):
        gamma = self.tree.compile("gamma", "lib-gamma", [(PACKAGE_ROOT, "src/lib.rs", None)])
        serde = self.tree.compile("serde", "lib-serde",
                                  [(TARGET_ROOT, "/home/x/.cargo/registry/src/serde/lib.rs", None)],
                                  env=[("SERDE_KNOB", "1")], deps=[gamma])
        own = self.tree.compile("alpha", "test-integration-test-common",
                                [(PACKAGE_ROOT, "tests/common.rs", None)], deps=[serde])

        found = self.inputs(self.tree.inputs_of(own, "common"))

        self.assertIn("crates/gamma/src/lib.rs", found.inputs)
        self.assertNotIn("/home/x/.cargo/registry/src/serde/lib.rs", found.inputs)
        self.assertNotIn("SERDE_KNOB", found.input_env)
        self.assertFalse([path for path in found.input_dirs if "serde" in path])


class TestBuildScripts(BuildInputsCase):
    """6. A build script's run unit: its output's declarations, and its compile unit's dep-info."""

    def scenario(self, lines, environ=None):
        self.tree.file("crates/beta/build.rs")
        self.tree.file("crates/beta/data/a.txt")
        self.tree.file("crates/beta/data/sub/b.txt")
        compiled = self.tree.compile("beta", "build-script-build-script-build", [(PACKAGE_ROOT, "build.rs", None)])
        ran = self.tree.run("beta", lines, deps=[compiled])
        lib = self.tree.compile("beta", "lib-beta", [(PACKAGE_ROOT, "src/lib.rs", None)],
                                env=[("BETA_SET", "1"), ("REIFY_KEEP", "k")], deps=[ran])
        own = self.tree.compile("alpha", "test-integration-test-common",
                                [(PACKAGE_ROOT, "tests/common.rs", None)], deps=[lib])
        return self.tree.inputs_of(own, "common", environ=environ)

    def test_declarations(self):
        outside = self.tree.scratch / "outside" / "libx.so.1"
        outside.parent.mkdir()
        outside.write_text("", encoding="utf-8")
        found = self.inputs(self.scenario([
            "cargo:rerun-if-changed=build.rs",
            "cargo::rerun-if-changed=data",
            f"cargo:rerun-if-changed={outside}",
            f"cargo:rerun-if-changed={CANON}/crates/beta/../beta/build.rs",
            "cargo:rerun-if-env-changed=BETA_KNOB",
            "cargo::rerun-if-env-changed=BETA_UNSET",
            "cargo:rustc-env=BETA_SET=1",
            "cargo:rustc-cfg=has_beta",
        ], environ={"BETA_KNOB": "3", "UNRELATED": "x"}))

        self.assertTrue({"crates/beta/build.rs", "crates/beta/data/a.txt", "crates/beta/data/sub/b.txt",
                         str(outside)} <= set(found.inputs))
        self.assertIn("crates/beta/data", found.input_dirs)
        self.assertEqual(found.input_env.get("BETA_KNOB"), "3")
        self.assertIn("BETA_UNSET", found.input_env)
        self.assertIsNone(found.input_env["BETA_UNSET"])
        self.assertNotIn("BETA_SET", found.input_env)
        self.assertEqual(found.input_env.get("REIFY_KEEP"), "k")
        self.assertNotIn("UNRELATED", found.input_env)

    def test_the_compile_unit_dep_info_is_walked(self):
        found = self.inputs(self.scenario(["cargo:rerun-if-env-changed=BETA_KNOB"]))

        self.assertIn("crates/beta/build.rs", found.inputs)

    def test_a_declared_path_that_does_not_exist(self):
        self.no_inputs(self.scenario(["cargo:rerun-if-changed=missing.txt"]), "missing.txt")

    def test_a_workspace_run_unit_without_declarations(self):
        self.no_inputs(self.scenario(["cargo:rustc-cfg=has_beta"]), "beta-")

    def test_a_precalculated_workspace_run_unit(self):
        lib_run = self.tree.run("beta", [], local=[{"Precalculated": "1700000000.0"}])
        own = self.tree.compile("alpha", "test-integration-test-common",
                                [(PACKAGE_ROOT, "tests/common.rs", None)], deps=[lib_run])

        self.no_inputs(self.tree.inputs_of(own, "common"), lib_run.dirname)

    def test_a_missing_output_file(self):
        ran = self.tree.run("beta", ["cargo:rerun-if-env-changed=BETA_KNOB"], write_output=False)
        own = self.tree.compile("alpha", "test-integration-test-common",
                                [(PACKAGE_ROOT, "tests/common.rs", None)], deps=[ran])

        self.no_inputs(self.tree.inputs_of(own, "common"), "output")


class TestInputEnv(BuildInputsCase):
    """7. dep-info env: recorded values kept, names cargo sets for a compile dropped."""

    CARGO_SET = [
        ("CARGO", "/usr/bin/cargo"),
        ("CARGO_PKG_NAME", "alpha"),
        ("CARGO_PKG_DESCRIPTION", "words"),
        ("CARGO_MANIFEST_DIR", "/ws/crates/alpha"),
        ("CARGO_MANIFEST_PATH", "/ws/crates/alpha/Cargo.toml"),
        ("CARGO_CRATE_NAME", "common"),
        ("CARGO_BIN_NAME", "reify"),
        ("CARGO_BIN_EXE_reify", "/ws/target/debug/reify"),
        ("CARGO_PRIMARY_PACKAGE", "1"),
        ("CARGO_TARGET_TMPDIR", "/ws/target/tmp"),
        ("CARGO_RUSTC_CURRENT_DIR", "/ws"),
        ("OUT_DIR", "/ws/target/debug/build/alpha-0/out"),
    ]

    def test_recorded_values_and_cargo_set_names(self):
        own = self.tree.compile("alpha", "test-integration-test-common", [(PACKAGE_ROOT, "tests/common.rs", None)],
                                env=[("REIFY_X", "1"), ("REIFY_UNSET", None), *self.CARGO_SET])

        found = self.inputs(self.tree.inputs_of(own, "common", environ={"REIFY_X": "other"}))

        self.assertEqual(dict(found.input_env), {"REIFY_X": "1", "REIFY_UNSET": None})

    def test_two_values_for_one_name(self):
        beta = self.tree.compile("beta", "lib-beta", [(PACKAGE_ROOT, "src/lib.rs", None)], env=[("REIFY_X", "2")])
        own = self.tree.compile("alpha", "test-integration-test-common", [(PACKAGE_ROOT, "tests/common.rs", None)],
                                env=[("REIFY_X", "1")], deps=[beta])

        self.no_inputs(self.tree.inputs_of(own, "common"), "REIFY_X")


class TestFixedInputs(BuildInputsCase):
    """8. The fixed inputs, every member's manifest, the files under the fixed dirs, and extra inputs."""

    def test_fixed_and_extra_inputs(self):
        own = self.tree.compile("alpha", "test-integration-test-common", [(PACKAGE_ROOT, "tests/common.rs", None)])

        found = self.inputs(self.tree.inputs_of(own, "common", extra=("scripts/harness_layout.py",)))

        self.assertTrue({*FIXED, "crates/alpha/Cargo.toml", "crates/beta/Cargo.toml", "crates/gamma/Cargo.toml",
                         ".cargo/config.toml", ".cargo/run-with-occt.sh", "scripts/harness_layout.py"}
                        <= set(found.inputs))
        self.assertIn(".cargo", found.input_dirs)
        self.assertEqual(list(found.inputs), sorted(set(found.inputs)))
        self.assertEqual(list(found.input_dirs), sorted(set(found.input_dirs)))


class TestNoInputs(BuildInputsCase):
    """9. What cannot be read or decoded sends the program without inputs, naming why."""

    def own(self, **kwargs):
        return self.tree.compile("alpha", "test-integration-test-common",
                                 [(PACKAGE_ROOT, "tests/common.rs", None)], **kwargs)

    def test_no_fingerprint_dir_for_the_binary(self):
        found = builtinputs.program_inputs(
            "target/debug/deps/common-00000000deadbeef", self.tree.checkout, PACKAGES, self.tree.index(),
            FIXED, FIXED_DIRS, {},
        )
        self.no_inputs(found, "00000000deadbeef")

    def test_a_record_that_is_not_an_object_with_deps_and_local(self):
        for case, record in {"a list": [], "no deps": {"local": []}, "no local": {"deps": []}}.items():
            with self.subTest(case):
                own = self.tree.unit("alpha", "test-integration-test-common", local=[], record=record)
                self.no_inputs(self.tree.inputs_of(own, "common"), own.dirname)

    def test_two_records_in_the_own_unit(self):
        own = self.own()
        directory = self.tree.profile / ".fingerprint" / own.dirname
        (directory / "test-integration-test-other.json").write_text("{}", encoding="utf-8")
        self.no_inputs(self.tree.inputs_of(own, "common"), own.dirname)

    def test_a_dep_hash_matched_by_no_hash_file(self):
        ghost = Unit("beta", "00000000000000ff", "lib-beta", 0xFEEDFACE)
        own = self.own(deps=[ghost])
        self.no_inputs(self.tree.inputs_of(own, "common"), struct.pack("<Q", 0xFEEDFACE).hex())

    def test_a_dep_hash_matched_by_two_hash_files(self):
        first = self.tree.compile("beta", "lib-beta", [(PACKAGE_ROOT, "src/lib.rs", None)], fingerprint=0xABCDEF)
        self.tree.compile("gamma", "lib-gamma", [(PACKAGE_ROOT, "src/lib.rs", None)], fingerprint=0xABCDEF)
        own = self.own(deps=[first])
        self.no_inputs(self.tree.inputs_of(own, "common"), struct.pack("<Q", 0xABCDEF).hex())

    def test_a_hash_shared_by_registry_units_only_walks_them_all(self):
        # Measured in a lane's debug target: crc32fast, generic-array and two icu
        # *_data crates each left two run-build-script units with one fingerprint.
        # They contribute no inputs, so walking every one of them is a superset.
        gamma = self.tree.compile("gamma", "lib-gamma", [(PACKAGE_ROOT, "src/lib.rs", None)])
        first = self.tree.run("crc32fast", [], local=[{"Precalculated": "1.4.2"}])
        self.tree.unit("crc32fast", RUN_HASHFILE, local=[{"Precalculated": "1.4.2"}], deps=[gamma],
                       fingerprint=first.fingerprint)
        own = self.own(deps=[first])

        found = self.inputs(self.tree.inputs_of(own, "common"))

        self.assertIn("crates/gamma/src/lib.rs", found.inputs)

    def test_a_hash_shared_with_a_workspace_unit_is_still_no_inputs(self):
        first = self.tree.run("crc32fast", [], local=[{"Precalculated": "1.4.2"}])
        self.tree.compile("gamma", "lib-gamma", [(PACKAGE_ROOT, "src/lib.rs", None)], fingerprint=first.fingerprint)
        own = self.own(deps=[first])
        self.no_inputs(self.tree.inputs_of(own, "common"), struct.pack("<Q", first.fingerprint).hex())

    def test_a_checksum_judged_unit(self):
        own = self.own(checksum=True)
        self.no_inputs(self.tree.inputs_of(own, "common"), "checksum")

    def test_a_missing_dep_info(self):
        own = self.own(write_dep_info=False)
        self.no_inputs(self.tree.inputs_of(own, "common"), "dep-test-integration-test-common")

    def test_undecodable_and_unknown_dep_info(self):
        valid = encode_depinfo([(PACKAGE_ROOT, "tests/common.rs", None)])
        cases = {
            "truncated": valid[:-2],
            "unknown encoding": valid[:5] + b"\x02" + valid[6:],
            "non-utf8 env": encode_depinfo([(PACKAGE_ROOT, "tests/common.rs", None)], [("K", "v")])[:-1] + b"\xff",
        }
        for case, data in cases.items():
            with self.subTest(case):
                own = self.own(dep_info_bytes=data)
                self.no_inputs(self.tree.inputs_of(own, "common"), "dep-test-integration-test-common")


class TestFingerprintIndex(BuildInputsCase):
    """The index is read once per profile and maps hash-file content to its unit."""

    def test_skips_records_dep_info_and_timestamps(self):
        unit = self.tree.compile("beta", "lib-beta", [(PACKAGE_ROOT, "src/lib.rs", None)])
        directory = self.tree.profile / ".fingerprint" / unit.dirname
        (directory / "invoked.timestamp").write_text("This file has an mtime of when this was started.")
        (directory / "output-lib-beta").write_text("{}")

        index = self.tree.index()

        self.assertEqual(index.units(struct.pack("<Q", unit.fingerprint).hex()), ((unit.dirname, "lib-beta"),))

    def test_one_index_serves_many_programs(self):
        beta = self.tree.compile("beta", "lib-beta", [(PACKAGE_ROOT, "src/lib.rs", None)])
        first = self.tree.compile("alpha", "test-integration-test-one", [(PACKAGE_ROOT, "tests/one.rs", None)],
                                  deps=[beta])
        second = self.tree.compile("alpha", "test-integration-test-two", [(PACKAGE_ROOT, "tests/two.rs", None)],
                                   deps=[beta])
        index = self.tree.index()

        one = self.inputs(self.tree.inputs_of(first, "one", index=index))
        two = self.inputs(self.tree.inputs_of(second, "two", index=index))

        self.assertIn("crates/beta/src/lib.rs", one.inputs)
        self.assertIn("crates/beta/src/lib.rs", two.inputs)
        self.assertNotIn("crates/alpha/tests/two.rs", one.inputs)


if __name__ == "__main__":
    unittest.main(verbosity=2)
