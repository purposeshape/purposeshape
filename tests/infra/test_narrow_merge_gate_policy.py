#!/usr/bin/env python3
"""
test_narrow_merge_gate_policy.py — the narrow merge gate's docs allowlist is
reader-censused (task 11729; docs/notes/narrow-merge-gate.md).

dark-factory's narrow merge gate lets a merge whose every changed path is an
allowlisted prose file (`narrow_merge_gate.docs_paths`) run reify's narrow
docs command instead of the full gate, and a Rust-comments-only merge run
the comments command set. A path the yaml's `git.merge_config_only_full_gate_globs`
or reify's `scripts/verify-pipeline-guard.sh requires-full-gate` claims is
forced back to the full gate. This member holds the policy to its census:

  A. shape: the block exists and is wired; every admitted path is prose;
  B. docs readers: a live, non-comment read of an admitted path is either
     forced to the full gate, or (for a tests/infra reader) covered by a
     scripts/verify-pipeline-infra-tests.txt row the narrow docs command
     runs, or listed with its reason in NOT_A_LIVE_READ
     (tests/infra/docs_reader_census.py, which derives the reads);
  C. Rust self-readers: a .rs file that a test reads as text (include_str!,
     a trybuild input or a path its recorded .stderr quotes) is forced, since
     a comment-only change to it can red that test and the comments set does
     not run it;
  D. comment-gated Rust files: a cargo test the comments set does not run
     turns on comment text in these files (a pinned or zero-count
     `// G-allow:` marker, or an escape marker its gate honours), so each is
     forced.

The census is a mechanical floor. Whole-subtree and whole-tree readers it
cannot see are censused by hand in docs/notes/narrow-merge-gate.md.

It mirrors dark-factory's two path matchers in small functions, with no
cross-repo import (precedent: tests/infra/test_unlimited_holder_lock_pins.py),
and reaches reify's own forcing through the guard script's public seam.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_narrow_merge_gate_policy.sh.
"""

import os
import re
import subprocess
import sys
import unittest
from fnmatch import fnmatchcase
from functools import lru_cache
from pathlib import Path

import yaml

sys.path.insert(0, str(Path(__file__).resolve().parent))
from docs_reader_census import (  # noqa: E402
    NOT_A_LIVE_READ,
    THIS_FILE as CENSUS,
    census_paths,
    crate_root,
    not_a_live_read,
    read_sites,
)
from infra_test_map import INFRA_MAP, map_rows  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[2]
ORCHESTRATOR_YAML = REPO_ROOT / "dark-factory-orchestrator.yaml"
GUARD = "scripts/verify-pipeline-guard.sh"
INFRA_TREE = "tests/infra/"
EXCLUDED_ADMITTED_PREFIXES = (".claude/", ".agents/")
SYMLINK_MODE = "120000"

INCLUDE = re.compile(
    r"include_(?:str|bytes)!\s*\(\s*(?:\"(?P<literal>[^\"]*)\"|concat!\s*\((?P<concat>[^;]*?)\)\s*\))",
    re.DOTALL,
)
MANIFEST_DIR = re.compile(r'^\s*env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*,(?P<rest>.*)$', re.DOTALL)
STRING_LITERAL = re.compile(r'"([^"]*)"')
TRYBUILD_HARNESS = "trybuild::TestCases"
TRYBUILD_INPUT = re.compile(r'"(tests/[^"]+)"')
STDERR_QUOTE = re.compile(r"-->\s+(\S+?\.rs)\b")

# reify-audit's G-allow pin tests (`cargo test -p reify-audit --test '*g_allow*'`, run with
# REIFY_REQUIRE_ORPHAN_AUDIT=1 by the gate): each named file must keep its `// G-allow:` marker, and a
# `const SCOPE` audit is held at orphan_count 0, so dropping any marker in that scope reds it.
G_ALLOW_PIN_TESTS = "crates/reify-audit/tests/*g_allow*.rs"
RS_PATH_LITERAL = re.compile(r'"(crates/[A-Za-z0-9_./-]+\.rs)"')
ZERO_ORPHAN_SCOPE = re.compile(r'^const SCOPE: &str = "(crates/[^"*]+)";', re.MULTILINE)
# (escape marker, the cargo test that honours it, the source prefix it scans): a file there that
# carries the marker loses its exemption when a comment-only change drops the marker.
ESCAPE_MARKER_GATES = (
    ("version-id-gate: allow", "crates/reify-eval/tests/version_id_discipline_gate.rs", "crates/reify-eval/src/"),
    ("ds-sentinel:allow", "crates/reify-audit/tests/pdssentinel.rs", "crates/reify-compiler/src/"),
)


def matches_path_glob(path: str, pattern: str) -> bool:
    """Mirror of dark-factory orchestrator/src/orchestrator/narrow_gate_class.py::matches_path_glob:
    a full match in which `*` and `?` stay within one path segment and a `**` segment spans any depth."""
    return _compiled_glob(pattern).fullmatch(path) is not None


@lru_cache(maxsize=256)
def _compiled_glob(pattern: str) -> re.Pattern:
    segments = pattern.split("/")
    last = len(segments) - 1
    return re.compile("".join(_segment_regex(segment, i == last) for i, segment in enumerate(segments)))


def _segment_regex(segment: str, is_last: bool) -> str:
    if segment == "**":
        return ".+" if is_last else "(?:[^/]+/)*"
    body = "".join("[^/]*" if c == "*" else "[^/]" if c == "?" else re.escape(c) for c in segment)
    return body if is_last else body + "/"


def config_only_glob_forces(path: str, globs) -> bool:
    """Mirror of dark-factory orchestrator/src/orchestrator/verify.py::_merge_config_only_diff_forces_full_gate
    for one path: fnmatchcase, so a shell-glob `*` crosses `/`."""
    return any(fnmatchcase(path, glob) for glob in globs)


def git(*args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(REPO_ROOT), *args], capture_output=True, text=True, check=True
    ).stdout


def guard_forced(paths) -> set[str]:
    """The paths `requires-full-gate` claims, one guard call per claimed path plus one: each exit 0
    names the first claimed path, which is peeled off before asking again."""
    remaining = sorted(set(paths))
    forced = set()
    while remaining:
        verdict = subprocess.run(
            ["bash", GUARD, "requires-full-gate", *remaining],
            cwd=REPO_ROOT, capture_output=True, text=True,
        )
        if verdict.returncode == 1:
            break
        if verdict.returncode != 0:
            raise AssertionError(f"{GUARD} requires-full-gate exited {verdict.returncode}: {verdict.stderr}")
        claimed = verdict.stdout.splitlines()[0].strip() if verdict.stdout.strip() else ""
        if claimed not in remaining:
            raise AssertionError(f"{GUARD} exited 0 naming {claimed!r}, which was not asked about")
        forced.add(claimed)
        remaining.remove(claimed)
    return forced


def reader_files(site: str) -> tuple[str, ...]:
    """The files that stand for an infra site in a map row: itself, and a .py's same-stem .sh wrapper."""
    return (site, site[: -len(".py")] + ".sh") if site.endswith(".py") else (site,)


class NarrowMergeGatePolicy(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        config = yaml.safe_load(ORCHESTRATOR_YAML.read_text(encoding="utf-8"))
        cls.block = config.get("narrow_merge_gate") or {}
        cls.docs_paths = cls.block.get("docs_paths") or []
        cls.force_globs = (config.get("git") or {}).get("merge_config_only_full_gate_globs") or []
        cls.tracked = frozenset(filter(None, git("ls-files", "-z").split("\0")))
        cls.admitted = sorted(
            path for path in cls.tracked if any(matches_path_glob(path, glob) for glob in cls.docs_paths)
        )
        cls._guard_cache = {}

    def forced(self, paths) -> set[str]:
        """Forced(p): the guard claims p, or a merge_config_only_full_gate_globs entry matches it."""
        paths = set(paths)
        unasked = sorted(p for p in paths if p not in self._guard_cache)
        claimed = guard_forced(unasked) if unasked else set()
        for path in unasked:
            self._guard_cache[path] = path in claimed
        return {p for p in paths if self._guard_cache[p] or config_only_glob_forces(p, self.force_globs)}

    # --- A. shape --------------------------------------------------------------------------------

    def test_a_block_is_wired(self):
        self.assertTrue(self.block, "dark-factory-orchestrator.yaml has no narrow_merge_gate block")
        self.assertFalse(
            self.block.get("reverify_docs_delta", False),
            "reverify_docs_delta stays off: no rebased tree is re-verified by the docs set alone",
        )
        commands = self.block.get("global_commands") or {}
        self.assertTrue((commands.get("docs") or {}).get("test_command"), "global_commands.docs.test_command")
        comments = commands.get("comments") or {}
        self.assertTrue(comments.get("lint_command"), "global_commands.comments.lint_command")
        self.assertTrue(comments.get("test_command"), "global_commands.comments.test_command")

    def test_a_admitted_paths_are_prose(self):
        self.assertTrue(self.admitted, f"docs_paths {self.docs_paths} admit no tracked path")
        for path in self.admitted:
            with self.subTest(path=path):
                self.assertTrue(path.endswith(".md"), f"{path} is admitted but is not a .md")
                self.assertFalse(
                    path.startswith(EXCLUDED_ADMITTED_PREFIXES), f"{path} is admitted from a machine-read tree"
                )

    def test_a_admitted_symlinks_point_at_admitted_paths(self):
        if not self.admitted:
            self.skipTest("nothing is admitted; test_a_admitted_paths_are_prose reds")
        admitted = set(self.admitted)
        for line in git("ls-files", "-s", "--", *self.admitted).splitlines():
            meta, path = line.split("\t", 1)
            mode, blob = meta.split()[:2]
            if mode != SYMLINK_MODE:
                continue
            target = os.path.normpath(os.path.join(os.path.dirname(path), git("cat-file", "-p", blob)))
            with self.subTest(path=path):
                self.assertIn(target, admitted, f"admitted symlink {path} -> {target}, which is not admitted")

    # --- B. docs readers -------------------------------------------------------------------------

    def sites(self):
        """docs_reader_census.read_sites over the docs the census covers and every admitted path."""
        return read_sites(REPO_ROOT, self.tracked, census_paths(self.tracked) | frozenset(self.admitted))

    def test_b_every_docs_read_is_forced_or_covered(self):
        admitted = frozenset(self.admitted)
        sites = {path: found for path, found in self.sites().items() if path in admitted}
        forced = self.forced(sites)
        rows = map_rows(REPO_ROOT)
        failures = []
        for path in sorted(sites):
            if path in forced:
                continue
            for site, number in sites[path]:
                if site.startswith(INFRA_TREE) and any(
                    artifact == path and fnmatchcase(reader, glob)
                    for artifact, glob in rows for reader in reader_files(site)
                ):
                    continue
                if not_a_live_read(site, path):
                    continue
                remedy = (
                    f"or add a `{path}  <glob matching {site}>` row to {INFRA_MAP}"
                    if site.startswith(INFRA_TREE)
                    else f"or add a NOT_A_LIVE_READ entry with its reason to {CENSUS}"
                )
                failures.append(
                    f"{path} is admitted by docs_paths and read at {site}:{number}: force it "
                    f"(git.merge_config_only_full_gate_globs or {GUARD}), {remedy}"
                )
        self.assertEqual(failures, [], "\n".join(failures))

    def test_b_not_a_live_read_entries_still_match(self):
        pairs = {(site, path) for path, found in self.sites().items() for site, _ in found}
        for site_glob, path_glob in NOT_A_LIVE_READ:
            with self.subTest(site=site_glob, path=path_glob):
                self.assertTrue(
                    any(fnmatchcase(s, site_glob) and fnmatchcase(p, path_glob) for s, p in pairs),
                    "a stale NOT_A_LIVE_READ entry: no read site matches it any more",
                )

    # --- C. Rust self-readers ------------------------------------------------------------------

    def rust_self_reads(self) -> dict[str, str]:
        """{read .rs path: why it is read as text}."""
        reads = {}
        for source in sorted(p for p in self.tracked if p.endswith(".rs")):
            text = (REPO_ROOT / source).read_text(encoding="utf-8", errors="replace")
            if "include_" in text:
                for target in self.include_targets(source, text):
                    reads[target] = f"include_str!/include_bytes! in {source}"
            if source.startswith("crates/") and "/tests/" in source and TRYBUILD_HARNESS in text:
                for target, why in self.trybuild_inputs(source, text).items():
                    reads[target] = why
        return reads

    def include_targets(self, source: str, text: str) -> list[str]:
        targets = []
        for match in INCLUDE.finditer(text):
            if match.group("literal") is not None:
                literal = match.group("literal")
                if literal.endswith(".rs"):
                    targets.append(os.path.normpath(os.path.join(os.path.dirname(source), literal)))
                continue
            concat = match.group("concat")
            parts = STRING_LITERAL.findall(concat)
            if not any(part.endswith(".rs") for part in parts):
                continue
            anchored = MANIFEST_DIR.match(concat)
            if anchored is None:
                raise AssertionError(f"{source}: an include of a .rs path this census cannot resolve: {concat!r}")
            relative = "".join(STRING_LITERAL.findall(anchored.group("rest"))).lstrip("/")
            targets.append(f"{crate_root(source, self.tracked)}/{relative}")
        for target in targets:
            self.assertIn(target, self.tracked, f"{source} includes {target}, which is not tracked")
        return targets

    def trybuild_inputs(self, source: str, text: str) -> dict[str, str]:
        crate = crate_root(source, self.tracked)
        inputs = {}
        for literal in TRYBUILD_INPUT.findall(text):
            glob = literal if any(c in literal for c in "*?[") else f"{literal.rstrip('/')}/*"
            members = sorted(p for p in self.tracked if fnmatchcase(p, f"{crate}/{glob}"))
            self.assertTrue(members, f"{source} names trybuild input {literal}, which holds no tracked file")
            for member in members:
                inputs[member] = f"trybuild input of {source}"
                if member.endswith(".stderr"):
                    quoted = (REPO_ROOT / member).read_text(encoding="utf-8", errors="replace")
                    for path in STDERR_QUOTE.findall(quoted):
                        inputs[f"{crate}/{path}"] = f"quoted by {member}"
        return inputs

    def test_c_rust_self_readers_are_forced(self):
        reads = self.rust_self_reads()
        self.assertTrue(reads, "premise: the census finds the include_str! self-readers")
        forced = self.forced(reads)
        unforced = [
            f"{path} is read as text ({why}) but is not forced to the full gate: add it to "
            "git.merge_config_only_full_gate_globs"
            for path, why in sorted(reads.items())
            if path not in forced
        ]
        self.assertEqual(unforced, [], "\n".join(unforced))

    # --- D. comment-gated Rust files -------------------------------------------------------------

    def comment_gated_files(self) -> dict[str, str]:
        """{tracked file: the comment a cargo test outside the comments set reads in it}."""
        gated = {}
        scopes = []
        for test in sorted(p for p in self.tracked if fnmatchcase(p, G_ALLOW_PIN_TESTS)):
            text = (REPO_ROOT / test).read_text(encoding="utf-8", errors="replace")
            for path in RS_PATH_LITERAL.findall(text):
                if path in self.tracked:
                    gated[path] = f"a `// G-allow:` marker {test} pins"
            scopes.extend((scope, test) for scope in ZERO_ORPHAN_SCOPE.findall(text))
        self.assertTrue(scopes, f"premise: a {G_ALLOW_PIN_TESTS} test declares an orphan_count-0 `const SCOPE`")
        for scope, test in scopes:
            members = sorted(p for p in self.tracked if p.startswith(f"{scope}/") and p.endswith(".rs"))
            self.assertTrue(members, f"premise: {test}'s audit scope {scope} holds tracked .rs files")
            for path in members:
                gated[path] = f"the orphan_count-0 audit scope {scope} of {test}"
        for marker, gate, prefix in ESCAPE_MARKER_GATES:
            self.assertIn(gate, self.tracked, f"premise: {gate} honours `{marker}`")
            carriers = git("grep", "-l", "-F", marker, "--", f"{prefix}*.rs").split()
            self.assertTrue(carriers, f"premise: some file under {prefix} carries `{marker}`")
            for path in carriers:
                gated[path] = f"a `{marker}` escape {gate} honours"
        return gated

    def test_d_comment_gated_rust_files_are_forced(self):
        gated = self.comment_gated_files()
        self.assertTrue(gated, "premise: the census finds the G-allow pins")
        forced = self.forced(gated)
        unforced = [
            f"{path} carries {why}, which a comment-only change can drop, but is not forced to the "
            "full gate: add it to git.merge_config_only_full_gate_globs"
            for path, why in sorted(gated.items())
            if path not in forced
        ]
        self.assertEqual(unforced, [], "\n".join(unforced))


if __name__ == "__main__":
    unittest.main()
