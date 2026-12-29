#!/usr/bin/env python3
"""
test_verify_pass_facts.py — reify_verify.passfacts: what the host contributes
to how a Rust test pass's programs are built and started (task 12928,
skip-unchanged-tests β1; PRD docs/prds/v0_6/skip-unchanged-tests.md, "The
programs of a verify").

Each case builds a checkout in a tempdir: .cargo/config.toml naming one
static library in a stub lib dir, .cargo/run-with-occt.sh, a copy of the real
scripts/lib_native_ld_path.sh, and environment.linux-64.lock. Stub
executables first on PATH stand in for rustc, c++, cc, ld and cargo-nextest;
each prints a version and records its argv and cwd, with shell builtins only,
so a case can narrow PATH to the stub dir alone.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_pass_facts.sh.
"""

import hashlib
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
REPO_ROOT = INFRA_DIR.parents[1]
sys.path.insert(0, str(REPO_ROOT / "scripts"))

from reify_verify import passfacts, programs  # noqa: E402

LAUNCH_FILES = (".cargo/config.toml", ".cargo/run-with-occt.sh", "scripts/lib_native_ld_path.sh")
VERSIONS = {
    "rustc": "rustc 1.96.0 (stub 2026-01-01)\nbinary: rustc\nhost: x86_64-unknown-linux-gnu\n",
    "c++": "c++ (Stub) 13.3.0\nCopyright stub\n",
    "cc": "cc (Stub) 13.3.0\nCopyright stub\n",
    "ld": "GNU ld (Stub) 2.42\nCopyright stub\n",
    "cargo-nextest": "cargo-nextest 0.9.136 (stub)\nrelease: 0.9.136\n",
}
STUB = """#!/bin/sh
printf '%s\\n' "$PWD" >> "$STUB_LOG/{name}.cwd"
printf '%s\\n' "$*" >> "$STUB_LOG/{name}.argv"
[ -e "$STUB_LOG/{name}.fail" ] && exit 3
while IFS= read -r line; do printf '%s\\n' "$line"; done < "$STUB_LOG/{name}.version"
"""


class Host:
    """A checkout, its stub tools and the environment the probes see."""

    def __init__(self, scratch):
        self.scratch = Path(scratch)
        self.root = self.scratch / "ws"
        self.bin = self.scratch / "bin"
        self.log = self.scratch / "log"
        self.libs = self.scratch / "libs"
        self.deps = self.scratch / "deps"
        for directory in (self.root / ".cargo", self.root / "scripts", self.bin, self.log, self.libs, self.deps):
            directory.mkdir(parents=True)
        (self.root / ".cargo" / "config.toml").write_text(
            "[target.x86_64-unknown-linux-gnu]\n"
            'runner = ".cargo/run-with-occt.sh"\n\n'
            "[target.x86_64-unknown-linux-gnu.foo]\n"
            f'rustc-link-search = ["native={self.libs}"]\n'
            'rustc-link-lib = ["static=foo", "stdc++"]\n',
            encoding="utf-8",
        )
        shutil.copy(REPO_ROOT / ".cargo" / "run-with-occt.sh", self.root / ".cargo" / "run-with-occt.sh")
        shutil.copy(REPO_ROOT / "scripts" / "lib_native_ld_path.sh", self.root / "scripts" / "lib_native_ld_path.sh")
        (self.root / "environment.linux-64.lock").write_text("@EXPLICIT\nhttps://stub/occt-8.0.2.conda\n")
        (self.libs / "libfoo.a").write_bytes(b"!<arch>\nfoo-1\n")
        (self.libs / "libstdc++.a").write_bytes(b"!<arch>\nnot a static lib of the config\n")
        for name, version in VERSIONS.items():
            self.stub(name, version)
        self.config = self.scratch / "nextest-config.toml"
        self.config.write_text(
            '[profile.default]\ndefault-filter = "not test(slow)"\n\n'
            '[[profile.default.overrides]]\nfilter = "test(a)"\nthreads-required = 2\n',
            encoding="utf-8",
        )
        self.environ = {
            "PATH": f"{self.bin}:/usr/bin:/bin",
            "STUB_LOG": str(self.log),
            "REIFY_NATIVE_LD_DEPS_DIR": str(self.deps),
            "REIFY_NATIVE_LD_SNAP_DIR": str(self.scratch / "no-snap"),
            "REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS": str(self.scratch / "no-system-occt"),
        }

    def stub(self, name, version):
        path = self.bin / name
        path.write_text(STUB.format(name=name), encoding="utf-8")
        path.chmod(0o755)
        (self.log / f"{name}.version").write_text(version, encoding="utf-8")

    def stamp(self, target, built_at):
        """Stamp the build dir `target` as canon_run.py stamps one built at `built_at`."""
        target.mkdir()
        (target / ".reify-build-root").write_text(f"{built_at}\n", encoding="utf-8")

    def recorded(self, name, what):
        return (self.log / f"{name}.{what}").read_text(encoding="utf-8").splitlines()


class PassFactsCase(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.host = Host(scratch.name)

    def stated(self, result):
        self.assertIsInstance(result, passfacts.Stated, getattr(result, "reason", result))
        return result.value

    def unstated(self, result, *names):
        self.assertIsInstance(result, passfacts.Unstated, result)
        for name in names:
            self.assertIn(name, result.reason)

    def facts(self, environ=None):
        return passfacts.pass_facts(self.host.root, environ or self.host.environ)


class TestPassFacts(PassFactsCase):
    def test_tool_versions(self):
        facts = self.stated(self.facts())

        self.assertEqual(facts["rustc"], VERSIONS["rustc"].rstrip("\n"))
        self.assertEqual(self.host.recorded("rustc", "cwd"), [str(self.host.root)])
        self.assertEqual(self.host.recorded("rustc", "argv"), ["-vV"])
        self.assertEqual(facts["cxx"], "c++ (Stub) 13.3.0")
        self.assertEqual(facts["cc"], "cc (Stub) 13.3.0")
        self.assertEqual(facts["ld"], "GNU ld (Stub) 2.42")
        self.assertEqual(self.host.recorded("c++", "argv"), ["--version"])

    def test_cxx_and_cc_follow_their_variables(self):
        self.host.stub("my-cxx", "my-cxx 9\n")
        self.host.stub("my-cc", "my-cc 8\n")

        facts = self.stated(self.facts({**self.host.environ, "CXX": "my-cxx", "CC": "my-cc"}))

        self.assertEqual((facts["cxx"], facts["cc"]), ("my-cxx 9", "my-cc 8"))

    def test_flags_are_the_set_flag_variables(self):
        environ = {
            **self.host.environ,
            "RUSTFLAGS": "-C debuginfo=1",
            "CARGO_INCREMENTAL": "0",
            "CARGO_PROFILE_DEV_DEBUG": "1",
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER": "clang",
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS": "-C link-arg=-fuse-ld=mold",
            "CARGO_TARGET_DIR": "/elsewhere",
            "RUSTC_WRAPPER": "sccache",
        }

        flags = json.loads(self.stated(self.facts(environ))["flags"])

        self.assertEqual(flags, {
            "RUSTFLAGS": "-C debuginfo=1",
            "CARGO_INCREMENTAL": "0",
            "CARGO_PROFILE_DEV_DEBUG": "1",
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER": "clang",
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS": "-C link-arg=-fuse-ld=mold",
        })
        self.assertEqual(json.loads(self.stated(self.facts())["flags"]), {})

    def test_flags_are_canonical(self):
        one = {**self.host.environ, "RUSTFLAGS": "x", "CARGO_INCREMENTAL": "0"}
        two = {"CARGO_INCREMENTAL": "0", **self.host.environ, "RUSTFLAGS": "x"}
        self.assertEqual(self.stated(self.facts(one))["flags"], self.stated(self.facts(two))["flags"])

    def test_native_lock_and_static_libs(self):
        facts = self.stated(self.facts())
        lock = (self.host.root / "environment.linux-64.lock").read_bytes()
        self.assertEqual(facts["native_lock"], hashlib.sha256(lock).hexdigest())

        (self.host.libs / "libstdc++.a").write_bytes(b"changed, but not static in the config")
        self.assertEqual(self.stated(self.facts())["static_libs"], facts["static_libs"])

        (self.host.libs / "libfoo.a").write_bytes(b"!<arch>\nfoo-2\n")
        self.assertNotEqual(self.stated(self.facts())["static_libs"], facts["static_libs"])

    def test_checkout_is_the_stamp_root_when_stamped(self):
        self.assertEqual(self.stated(self.facts())["checkout"], str(self.host.root))

        self.host.stamp(self.host.root / "target", "/canon/ws")
        self.assertEqual(self.stated(self.facts())["checkout"], "/canon/ws")

        elsewhere = self.host.scratch / "elsewhere"
        elsewhere.mkdir()
        environ = {**self.host.environ, "CARGO_TARGET_DIR": str(elsewhere)}
        self.assertEqual(self.stated(self.facts(environ))["checkout"], str(self.host.root))

    def test_checkout_reads_the_stamp_where_cargo_builds(self):
        """cargo takes CARGO_BUILD_TARGET_DIR for its build dir too, when CARGO_TARGET_DIR is not set."""
        self.host.stamp(self.host.root / "elsewhere", "/canon/ws")
        environ = {**self.host.environ, "CARGO_BUILD_TARGET_DIR": "elsewhere"}
        self.assertEqual(self.stated(self.facts(environ))["checkout"], "/canon/ws")

    def test_every_fact_is_a_string(self):
        facts = self.stated(self.facts())
        self.assertEqual(set(facts), {"rustc", "cxx", "cc", "ld", "flags", "native_lock", "static_libs", "checkout"})
        self.assertTrue(all(isinstance(value, str) for value in facts.values()))

    def test_unstated_names_the_missing_piece(self):
        def stubs_only():  # the host's own /usr/bin/c++ must not answer
            return {"PATH": str(self.host.bin)}

        cases = {
            "c++": (lambda: (self.host.bin / "c++").unlink(), stubs_only),
            "rustc": (lambda: (self.host.log / "rustc.fail").touch(), dict),
            "libfoo.a": (lambda: (self.host.libs / "libfoo.a").unlink(), dict),
            "environment.linux-64.lock": (lambda: (self.host.root / "environment.linux-64.lock").unlink(), dict),
        }
        for name, (damage, environ) in cases.items():
            with self.subTest(name):
                self.setUp()
                damage()
                self.unstated(self.facts({**self.host.environ, **environ()}), name)

    def test_the_stubs_answer_on_the_stub_path_alone(self):
        facts = self.stated(self.facts({**self.host.environ, "PATH": str(self.host.bin)}))
        self.assertEqual(facts["cxx"], "c++ (Stub) 13.3.0")


class TestBuildDir(PassFactsCase):
    """Where cargo builds the checkout, and the root its stamp names: the checkout fact and the open document's path
    translation both read it here."""

    def build_dir(self, **variables):
        return self.stated(passfacts.build_dir(self.host.root, {**self.host.environ, **variables}))

    def test_the_target_variables_choose_the_dir(self):
        cases = {
            "neither": ({}, self.host.root / "target"),
            "relative to the root": ({"CARGO_TARGET_DIR": "out"}, self.host.root / "out"),
            "cargo's config variable": ({"CARGO_BUILD_TARGET_DIR": "/built/here"}, Path("/built/here")),
            "both": ({"CARGO_TARGET_DIR": "/wins", "CARGO_BUILD_TARGET_DIR": "/loses"}, Path("/wins")),
        }
        for name, (variables, expected) in cases.items():
            with self.subTest(name):
                self.assertEqual(self.build_dir(**variables), passfacts.BuildDir(expected, None))

    def test_a_stamp_names_the_root_it_was_built_at(self):
        self.host.stamp(self.host.root / "target", "/canon/ws")
        self.assertEqual(self.build_dir(), passfacts.BuildDir(self.host.root / "target", "/canon/ws"))

    def test_an_unreadable_stamp_is_unstated(self):
        (self.host.root / "target" / ".reify-build-root").mkdir(parents=True)
        self.unstated(passfacts.build_dir(self.host.root, self.host.environ), ".reify-build-root")
        self.unstated(self.facts(), ".reify-build-root")


class TestPassLaunch(PassFactsCase):
    def launch(self, environ=None, config=None):
        return passfacts.pass_launch(self.host.root, environ or self.host.environ, config or self.host.config)

    def test_launch(self):
        launch = self.stated(self.launch())

        self.assertIsInstance(launch, programs.Launch)
        self.assertEqual(launch.files, LAUNCH_FILES)
        self.assertEqual(launch.facts["loader_path"], "")
        self.assertEqual(launch.facts["nextest"], "cargo-nextest 0.9.136 (stub)")
        self.assertEqual(self.host.recorded("cargo-nextest", "argv"), ["nextest --version"])
        self.assertEqual(launch.facts["nextest_config"], hashlib.sha256(self.host.config.read_bytes()).hexdigest())

    def test_the_loader_path_follows_the_lib(self):
        (self.host.deps / "libTKernel.so.8").write_bytes(b"")

        launch = self.stated(self.launch())

        self.assertEqual(launch.facts["loader_path"], str(self.host.deps))

    def test_the_config_counts_by_content_not_path(self):
        copy = self.host.scratch / "elsewhere" / "config.toml"
        copy.parent.mkdir()
        shutil.copy(self.host.config, copy)
        first = self.stated(self.launch()).facts["nextest_config"]

        self.assertEqual(self.stated(self.launch(config=copy)).facts["nextest_config"], first)
        copy.write_bytes(copy.read_bytes() + b" ")
        self.assertNotEqual(self.stated(self.launch(config=copy)).facts["nextest_config"], first)

    def test_unstated_names_the_missing_piece(self):
        cases = {
            ".cargo/run-with-occt.sh": (lambda: (self.host.root / ".cargo" / "run-with-occt.sh").unlink(), None),
            "missing.toml": (lambda: None, "missing.toml"),
            "lib_native_ld_path.sh": (
                lambda: (self.host.root / "scripts" / "lib_native_ld_path.sh").write_text("return 1\n"),
                None,
            ),
            "cargo-nextest": (lambda: (self.host.log / "cargo-nextest.fail").touch(), None),
        }
        for name, (damage, config) in cases.items():
            with self.subTest(name):
                self.setUp()
                damage()
                self.unstated(self.launch(config=self.host.scratch / config if config else None), name)


class TestConfigFiltersOf(PassFactsCase):
    def test_filters_of_the_config(self):
        self.assertEqual(
            self.stated(passfacts.config_filters_of(self.host.config)),
            (("profile.default.default-filter", "not test(slow)"), ("profile.default.overrides[0].filter", "test(a)")),
        )

    def test_unreadable_or_invalid(self):
        self.unstated(passfacts.config_filters_of(self.host.scratch / "absent.toml"), "absent.toml")
        bad = self.host.scratch / "bad.toml"
        bad.write_text("[profile\n", encoding="utf-8")
        self.unstated(passfacts.config_filters_of(bad), "bad.toml")


if __name__ == "__main__":
    unittest.main(verbosity=2)
