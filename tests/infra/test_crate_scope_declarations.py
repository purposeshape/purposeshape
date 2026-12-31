#!/usr/bin/env python3
"""
test_crate_scope_declarations.py — the crate scope classes each crate declares
in its own manifest, [package.metadata.reify-scope], and their one reader in
scripts/reify_path_attribution.py (S18 υ, task 9313).

- TestScopeTableReader: crate_scope_classes and scope_class_members over
  synthetic `cargo metadata` dicts.
- TestCli: the `scope-members` and `scope-manifests` verbs, over a scratch
  workspace holding a copy of the module, manifests and nothing else, with no
  cargo on PATH.
- TestWorkspaceDeclarations: this checkout's own tables. The module's
  cargo-less feed agrees with cargo's, no table sits outside the workspace,
  and every class has a member.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_crate_scope_declarations.sh.
"""

import json
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
MODULE = REPO_ROOT / "scripts" / "reify_path_attribution.py"

sys.path.insert(0, str(MODULE.parent))
import reify_path_attribution as rpa  # noqa: E402

ScopeClass = rpa.ScopeClass

# A package entry with no `metadata` key at all, as against a null one.
NO_METADATA_KEY = object()


def cargo_metadata(members, others=None):
    """`cargo metadata` output: `members` and `others` map a package name to its [package.metadata]."""

    def packages(table):
        return [
            {"id": f"path+file:///w/{name}#0.1.0", "name": name}
            | ({} if package_metadata is NO_METADATA_KEY else {"metadata": package_metadata})
            for name, package_metadata in table.items()
        ]

    own = packages(members)
    return {"workspace_members": [package["id"] for package in own], "packages": own + packages(others or {})}


def scope(**keys):
    return {rpa.SCOPE_TABLE: keys}


class TestScopeTableReader(unittest.TestCase):
    def assert_refused(self, call, *names):
        with self.assertRaises(rpa.ScopeDeclarationError) as caught:
            call()
        for name in names:
            self.assertIn(name, str(caught.exception))

    def test_maps_every_member_to_its_declared_classes(self):
        metadata = cargo_metadata(
            {
                "reads-corpus": scope(corpus_reader=True, release_sensitive=False),
                "in-two": scope(release_sensitive=True, harness_consolidatable=True),
                "empty-table": scope(),
                "other-tool": {"docs": {"all-features": True}},
                "null-metadata": None,
                "no-metadata": NO_METADATA_KEY,
            },
            others={"registry-crate": scope(corpus_reader=True)},
        )
        self.assertEqual(
            rpa.crate_scope_classes(metadata),
            {
                "reads-corpus": frozenset({ScopeClass.CORPUS_READER}),
                "in-two": frozenset({ScopeClass.RELEASE_SENSITIVE, ScopeClass.HARNESS_CONSOLIDATABLE}),
                "empty-table": frozenset(),
                "other-tool": frozenset(),
                "null-metadata": frozenset(),
                "no-metadata": frozenset(),
            },
        )

    def test_unknown_key_is_refused_naming_the_known_ones(self):
        self.assert_refused(
            lambda: rpa.crate_scope_classes(cargo_metadata({"misspelt": scope(corpus_raeder=True)})),
            "misspelt",
            "corpus_raeder",
            *(scope_class.value for scope_class in ScopeClass),
        )

    def test_non_bool_value_is_refused(self):
        for value in ("true", 1, 0, ["x"], None):
            with self.subTest(value=value):
                self.assert_refused(
                    lambda: rpa.crate_scope_classes(cargo_metadata({"typed": scope(release_sensitive=value)})),
                    "typed",
                    "release_sensitive",
                    repr(value),
                )

    def test_a_scope_that_is_not_a_table_is_refused(self):
        self.assert_refused(
            lambda: rpa.crate_scope_classes(cargo_metadata({"scalar": {rpa.SCOPE_TABLE: True}})),
            "scalar",
            rpa.SCOPE_TABLE,
        )

    def test_members_of_a_class(self):
        metadata = cargo_metadata(
            {
                "a": scope(corpus_reader=True),
                "b": scope(corpus_reader=True, release_sensitive=True),
                "c": scope(corpus_reader=False),
                "d": NO_METADATA_KEY,
            }
        )
        self.assertEqual(rpa.scope_class_members(metadata, ScopeClass.CORPUS_READER), {"a", "b"})
        self.assertEqual(rpa.scope_class_members(metadata, ScopeClass.RELEASE_SENSITIVE), {"b"})

    def test_a_class_nobody_declares_is_refused(self):
        metadata = cargo_metadata({"a": scope(corpus_reader=True)})
        self.assert_refused(
            lambda: rpa.scope_class_members(metadata, ScopeClass.RELEASE_SENSITIVE), "release_sensitive"
        )


ROOT_MANIFEST = '[workspace]\nmembers = ["crates/beta", "gui/alpha"]\n'
BETA = "crates/beta/Cargo.toml"
ALPHA = "gui/alpha/Cargo.toml"


def member_manifest(name, *lines):
    return "\n".join(
        [f'[package]\nname = "{name}"\nversion.workspace = true\n\n[package.metadata.{rpa.SCOPE_TABLE}]', *lines, ""]
    )


WORKSPACE = {
    "Cargo.toml": ROOT_MANIFEST,
    BETA: member_manifest("beta", "release_sensitive = true"),
    ALPHA: member_manifest("alpha", "release_sensitive = true", "corpus_reader = true"),
}


class TestCli(unittest.TestCase):
    def run_cli(self, *args, edits=None):
        """The module's CLI over WORKSPACE with `edits` ({path: text, or None to omit it}) applied."""
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            script = root / "scripts" / MODULE.name
            script.parent.mkdir()
            shutil.copyfile(MODULE, script)
            for rel, text in {**WORKSPACE, **(edits or {})}.items():
                if text is None:
                    continue
                (root / rel).parent.mkdir(parents=True, exist_ok=True)
                (root / rel).write_text(text)
            no_tools = root / "empty-path"
            no_tools.mkdir()
            return subprocess.run(
                [sys.executable, "-S", str(script), *args],
                cwd=no_tools,
                env={"PATH": str(no_tools)},
                stdin=subprocess.DEVNULL,
                capture_output=True,
                text=True,
            )

    def assert_refused(self, proc, *names):
        self.assertEqual((proc.returncode, proc.stdout), (1, ""), proc.stderr)
        self.assertEqual(len(proc.stderr.splitlines()), 1, proc.stderr)
        for name in names:
            self.assertIn(name, proc.stderr)

    def test_scope_members_prints_the_class_sorted(self):
        proc = self.run_cli("scope-members", "release_sensitive")
        self.assertEqual((proc.returncode, proc.stdout, proc.stderr), (0, "alpha\nbeta\n", ""))

    def test_scope_members_refusals_name_the_cause(self):
        for label, edits, names in (
            ("a class nobody declares", {}, ("harness_consolidatable",)),
            ("a missing member manifest", {BETA: None}, (BETA,)),
            ("an unparsable manifest", {ALPHA: "[package\n"}, (ALPHA,)),
            ("a misspelt key", {BETA: member_manifest("beta", "corpus_raeder = true")}, ("beta", "corpus_raeder")),
            ("a member with no package name", {BETA: "[dependencies]\n"}, (BETA,)),
            ("a glob member", {"Cargo.toml": '[workspace]\nmembers = ["crates/*"]\n'}, ("Cargo.toml", "crates/*")),
        ):
            with self.subTest(label):
                self.assert_refused(self.run_cli("scope-members", "harness_consolidatable", edits=edits), *names)

    def test_an_unknown_class_is_a_usage_error(self):
        proc = self.run_cli("scope-members", "no_such_class")
        self.assertEqual((proc.returncode, proc.stdout), (2, ""), proc.stderr)
        self.assertIn("no_such_class", proc.stderr)

    def test_scope_manifests_lists_the_root_and_each_member(self):
        proc = self.run_cli("scope-manifests")
        self.assertEqual((proc.returncode, proc.stderr), (0, ""))
        self.assertEqual(proc.stdout.splitlines(), ["Cargo.toml", BETA, ALPHA])

    def test_a_package_in_the_root_manifest_is_a_member(self):
        edits = {"Cargo.toml": f'{ROOT_MANIFEST}\n{member_manifest("root-crate", "harness_consolidatable = true")}'}
        members = self.run_cli("scope-members", "harness_consolidatable", edits=edits)
        self.assertEqual((members.returncode, members.stdout, members.stderr), (0, "root-crate\n", ""))
        manifests = self.run_cli("scope-manifests", edits=edits)
        self.assertEqual(manifests.stdout.splitlines(), ["Cargo.toml", BETA, ALPHA])

    def test_scope_manifests_without_a_root_manifest_is_refused(self):
        self.assert_refused(self.run_cli("scope-manifests", edits={"Cargo.toml": None}), "Cargo.toml")


def checkout_lines(*argv):
    return subprocess.run(
        argv, cwd=REPO_ROOT, stdin=subprocess.DEVNULL, capture_output=True, text=True, check=True
    ).stdout


class TestWorkspaceDeclarations(unittest.TestCase):
    def test_the_manifests_declare_what_cargo_reports(self):
        reported = json.loads(checkout_lines("cargo", "metadata", "--no-deps", "--offline", "--format-version", "1"))
        self.assertEqual(
            rpa.crate_scope_classes(rpa.manifest_metadata(REPO_ROOT)), rpa.crate_scope_classes(reported)
        )

    def test_no_table_sits_outside_the_workspace(self):
        tracked = [rel for rel in checkout_lines("git", "ls-files", "-z", "--", "*Cargo.toml").split("\0") if rel]
        declaring = {
            rel
            for rel in tracked
            if rpa.SCOPE_TABLE
            in tomllib.loads((REPO_ROOT / rel).read_text()).get("package", {}).get("metadata", {})
        }
        self.assertTrue(declaring, "no tracked manifest declares a scope table")
        self.assertLessEqual(declaring, set(rpa.workspace_manifests(REPO_ROOT)))

    def test_every_class_has_a_member(self):
        metadata = rpa.manifest_metadata(REPO_ROOT)
        for scope_class in ScopeClass:
            with self.subTest(scope_class.value):
                self.assertTrue(rpa.scope_class_members(metadata, scope_class))


if __name__ == "__main__":
    unittest.main()
