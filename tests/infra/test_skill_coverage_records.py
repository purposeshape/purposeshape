#!/usr/bin/env python3
"""
test_skill_coverage_records.py — the gate that fails when code a
formal-verification skill's check covers changes without the skill's coverage
record being re-confirmed.

The gate checks every record RECORD_GLOB finds, `.claude/skills/*/coverage.toml`:
a skill's coverage record is gated by being there, with no list to add it to.
A record anywhere else (nested under a skill, or above the skills) is not
found. A tree where the glob finds no record at all fails, so a wrong root or
glob cannot pass vacuously.

A coverage record is a TOML file beside its skill: one [[file]] table per
covered file, with `path` (repo-root-relative), `blob` (the file's
`git hash-object` id when the check was last confirmed against it) and `what`
(what of the file the check describes). The gate fails while any listed file's
current id differs from its recorded one, and its report names the record, each
drifted file, how to read the change, and the SKILL.md beside the record. A
record that is refused (missing, not TOML, or breaking an invariant) fails on
its own, and the other records are still checked.

Three classes, which the wrapper runs each as an assert of its own:
- RecordAgainstAFixtureTree drives the checker of one record on private temp
  trees, so the gate is shown not to pass vacuously;
- GateOverAFixtureSkillsTree drives discovery and gate_failures on a temp tree
  of skills, so a change is shown to fail each record that lists it, naming
  its skill;
- CoveredCodeMatchesItsRecord is the gate: every discovered record against
  this checkout.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_skill_coverage_records.sh.
"""

import os
import re
import subprocess
import tempfile
import tomllib
import unittest
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from typing import NoReturn

REPO_ROOT = Path(__file__).resolve().parents[2]

# Where a skill's coverage record lives; every record found here is gated.
RECORD_GLOB = ".claude/skills/*/coverage.toml"


# ── The checker ─────────────────────────────────────────────────────────────


@dataclass(frozen=True)
class CoveredFile:
    """One [[file]] entry of a coverage record."""

    path: str
    blob: str
    what: str


class RecordError(ValueError):
    """A coverage record that is missing, not TOML, or breaks an invariant."""


@dataclass(frozen=True)
class Drift:
    """A listed file whose id is not the recorded one; `current` None: gone."""

    path: str
    recorded: str
    current: str | None


_ENTRY_KEYS = ("path", "blob", "what")
_BLOB_ID = re.compile(r"[0-9a-f]{40}")


def load_record(record_path: Path) -> tuple[CoveredFile, ...]:
    """The entries of the record at `record_path`, or RecordError."""
    try:
        text = record_path.read_text()
    except FileNotFoundError:
        raise RecordError(f"{record_path}: no coverage record at this path") from None
    try:
        data = tomllib.loads(text)
    except tomllib.TOMLDecodeError as err:
        raise RecordError(f"{record_path}: not TOML: {err}") from None
    return _validated(record_path, data)


def _validated(record_path: Path, data: dict) -> tuple[CoveredFile, ...]:
    """Every invariant of a record, in one place."""

    def refuse(invariant, value) -> NoReturn:
        raise RecordError(f"{record_path}: {invariant}: {value!r}")

    extra = sorted(set(data) - {"file"})
    if extra:
        refuse("a record holds only [[file]] tables", extra)
    entries = data.get("file")
    if not isinstance(entries, list) or not entries:
        refuse("a record lists at least one [[file]], or it gates nothing", str(record_path))
    seen = set()
    record = []
    for entry in entries:
        if not isinstance(entry, dict):
            refuse("each file entry is a [[file]] table", entry)
        unknown = sorted(set(entry) - set(_ENTRY_KEYS))
        if unknown:
            refuse(f"a [[file]] holds only {', '.join(_ENTRY_KEYS)}", unknown)
        path, blob, what = (entry.get(key) for key in _ENTRY_KEYS)
        if not isinstance(path, str) or not path:
            refuse("each [[file]] has a path", entry)
        pure = PurePosixPath(path)
        if pure.is_absolute() or ".." in pure.parts or pure.as_posix() != path:
            refuse("a path is repo-root-relative, in normal form, with no '..'", path)
        if path in seen:
            refuse("a path is listed once", path)
        seen.add(path)
        if not isinstance(blob, str) or not _BLOB_ID.fullmatch(blob):
            refuse(f"the blob of {path} is a 40-digit lowercase hex id", blob)
        if not isinstance(what, str) or not what.strip():
            refuse("each [[file]] says what of it the check describes", path)
        record.append(CoveredFile(path, blob, what))
    return tuple(record)


def blob_ids(root: Path, rels) -> dict[str, str | None]:
    """`git hash-object` of each `root/rel`; None where that is not a file.

    One git call for all of them, which prints one id per path in argument
    order, so the cost of a record does not grow by a fork per covered file.
    """
    ids: dict[str, str | None] = dict.fromkeys(rels)
    files = [rel for rel in ids if (root / rel).is_file()]
    if not files:
        return ids
    # A hook's GIT_DIR / GIT_INDEX_FILE must not reach git (the task #7106 class).
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    try:
        done = subprocess.run(
            ["git", "hash-object", "--", *files],
            cwd=root,
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
    except subprocess.CalledProcessError as err:
        raise RuntimeError(
            f"git hash-object of {len(files)} file(s) in {root} failed: {err.stderr.strip()}"
        ) from err
    printed = done.stdout.splitlines()
    if len(printed) != len(files):
        raise RuntimeError(
            f"git hash-object printed {len(printed)} id(s) for {len(files)} file(s) in {root}"
        )
    ids.update(zip(files, printed))
    return ids


def drifted(root: Path, record) -> tuple[Drift, ...]:
    """Each listed file whose id under `root` is not its recorded blob."""
    current = blob_ids(root, [covered.path for covered in record])
    return tuple(
        Drift(covered.path, covered.blob, current[covered.path])
        for covered in record
        if current[covered.path] != covered.blob
    )


def _shown(path: Path) -> str:
    try:
        return str(path.relative_to(REPO_ROOT))
    except ValueError:
        return str(path)


def report(record_path: Path, drifts) -> str:
    """What the gate prints: the record, each drifted file, what to do."""
    record = _shown(record_path)
    skill = _shown(record_path.parent / "SKILL.md")
    lines = [f"{record}: {len(drifts)} listed file(s) changed since the record was confirmed:"]
    for drift in drifts:
        if drift.current is None:
            lines.append(f"  {drift.path}: recorded {drift.recorded}, now gone")
            lines.append("    a moved or split file is re-pointed in the record")
        else:
            lines.append(f"  {drift.path}: recorded {drift.recorded}, now {drift.current}")
            lines.append(f"    read: git cat-file -p {drift.recorded} | diff -u - {drift.path}")
    lines += [
        f'Re-confirm the record as "Re-confirming the record" in {skill} says,',
        "then set each blob to its current id in the same change.",
        "Updating the ids without re-confirming defeats this gate.",
    ]
    return "\n".join(lines)


def coverage_records(root: Path) -> tuple[Path, ...]:
    """Every skill's coverage record under `root`, in path order."""
    return tuple(sorted(root.glob(RECORD_GLOB)))


def gate_failures(root: Path) -> tuple[str, ...]:
    """One text per record under `root` that fails, in coverage_records order.

    A refused record is its refusal; a record with drift is its report. A
    tree with no record at all is one failure, since the gate would gate
    nothing there.
    """
    records = coverage_records(root)
    if not records:
        return (
            f"no coverage record matches {RECORD_GLOB} under {root}: "
            "the gate then gates nothing",
        )
    failures = []
    for record_path in records:
        try:
            record = load_record(record_path)
        except RecordError as err:
            failures.append(str(err))
            continue
        drifts = drifted(root, record)
        if drifts:
            failures.append(report(record_path, drifts))
    return tuple(failures)


# ── The gate ────────────────────────────────────────────────────────────────


class CoveredCodeMatchesItsRecord(unittest.TestCase):
    """Every listed file of every skill's record is as the record confirmed it."""

    def test_every_listed_file_has_its_recorded_blob(self):
        failures = gate_failures(REPO_ROOT)
        if failures:
            self.fail("\n\n".join(failures))


# ── Fixture-tree tests ──────────────────────────────────────────────────────


def _git_blob(root, rel):
    """The id git gives `root/rel`, computed by this test, not by the module."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    return subprocess.run(
        ["git", "hash-object", "--", rel],
        cwd=root,
        env=env,
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()


def _entry(path, blob, what="what the check describes of it"):
    return f"[[file]]\npath = '{path}'\nblob = '{blob}'\nwhat = '''{what}'''\n"


class RecordAgainstAFixtureTree(unittest.TestCase):
    """load_record, drifted and report on a small tree written by each test."""

    FILES = {
        "src/alpha.rs": "fn alpha() {}\n",
        "src/beta.rs": "fn beta() {}\n",
        "src/gamma/delta.rs": "fn delta() {}\n",
    }

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        for rel, text in self.FILES.items():
            (self.root / rel).parent.mkdir(parents=True, exist_ok=True)
            (self.root / rel).write_text(text)
        self.record_path = self.root / "fixture-skill" / "coverage.toml"
        self.record_path.parent.mkdir()
        self.ids = {rel: _git_blob(self.root, rel) for rel in self.FILES}
        self.write_record(self.ids)

    def write_record(self, ids):
        self.record_path.write_text(
            "# a fixture coverage record\n\n"
            + "\n".join(_entry(rel, blob) for rel, blob in ids.items())
        )

    def drifts(self):
        return drifted(self.root, load_record(self.record_path))

    def edit_by_one_character(self, rel):
        with open(self.root / rel, "a") as f:
            f.write("x")

    def test_a_record_that_agrees_with_its_tree_shows_no_drift(self):
        self.assertEqual(self.drifts(), ())

    def test_a_one_character_edit_is_drift_of_that_file_alone(self):
        self.edit_by_one_character("src/beta.rs")
        new_id = _git_blob(self.root, "src/beta.rs")
        self.assertNotEqual(new_id, self.ids["src/beta.rs"])

        drifts = self.drifts()

        self.assertEqual(len(drifts), 1, drifts)
        self.assertEqual(drifts[0].path, "src/beta.rs")
        self.assertEqual(drifts[0].recorded, self.ids["src/beta.rs"])
        self.assertEqual(drifts[0].current, new_id)

    def test_setting_the_drifted_file_s_blob_to_its_new_id_clears_the_drift(self):
        self.edit_by_one_character("src/beta.rs")
        self.assertEqual(len(self.drifts()), 1)

        self.write_record({**self.ids, "src/beta.rs": _git_blob(self.root, "src/beta.rs")})

        self.assertEqual(self.drifts(), ())

    def test_a_listed_file_that_is_gone_is_drift_with_no_current_id(self):
        (self.root / "src/gamma/delta.rs").unlink()

        drifts = self.drifts()

        self.assertEqual(len(drifts), 1, drifts)
        self.assertEqual(drifts[0].path, "src/gamma/delta.rs")
        self.assertEqual(drifts[0].recorded, self.ids["src/gamma/delta.rs"])
        self.assertIsNone(drifts[0].current)

    def test_a_gone_file_between_two_listed_files_leaves_their_ids_in_place(self):
        # The ids of the files on either side are read with the gone one skipped.
        (self.root / "src/beta.rs").unlink()

        drifts = self.drifts()

        self.assertEqual(len(drifts), 1, drifts)
        self.assertEqual(drifts[0].path, "src/beta.rs")
        self.assertIsNone(drifts[0].current)

    def test_the_report_names_the_record_and_each_drifted_file_with_both_ids(self):
        self.edit_by_one_character("src/alpha.rs")
        (self.root / "src/gamma/delta.rs").unlink()
        drifts = self.drifts()
        self.assertEqual(len(drifts), 2, drifts)

        text = report(self.record_path, drifts)

        # Its tail, as the record may be shown relative to the repository.
        self.assertIn("fixture-skill/coverage.toml", text)
        self.assertIn("src/alpha.rs", text)
        self.assertIn(self.ids["src/alpha.rs"], text)
        self.assertIn(_git_blob(self.root, "src/alpha.rs"), text)
        self.assertIn("src/gamma/delta.rs", text)
        self.assertIn(self.ids["src/gamma/delta.rs"], text)
        self.assertNotIn("src/beta.rs", text)

    def test_a_malformed_or_missing_record_is_refused_naming_what_is_wrong(self):
        alpha = self.ids["src/alpha.rs"]
        beta = self.ids["src/beta.rs"]
        cases = {
            "no [[file]] entries": ("# nothing listed\n", None),
            "not TOML": ("[[file]\npath = 'src/alpha.rs'\n", None),
            "a path listed twice": (
                _entry("src/alpha.rs", alpha) + _entry("src/alpha.rs", alpha),
                "src/alpha.rs",
            ),
            "an unknown key": (_entry("src/alpha.rs", alpha) + "blobb = 'x'\n", "blobb"),
            "a blob in upper case": (_entry("src/alpha.rs", alpha.upper()), alpha.upper()),
            "a blob too short": (_entry("src/alpha.rs", alpha[:12]), alpha[:12]),
            "no what": (
                f"[[file]]\npath = 'src/beta.rs'\nblob = '{beta}'\n",
                "src/beta.rs",
            ),
            "an empty what": (_entry("src/beta.rs", beta, what=""), "src/beta.rs"),
            "an absolute path": (_entry("/src/alpha.rs", alpha), "/src/alpha.rs"),
            "a path through ..": (
                _entry("src/../src/alpha.rs", alpha),
                "src/../src/alpha.rs",
            ),
            # Two spellings of one path would slip past the listed-once check.
            "a path with a leading ./": (_entry("./src/alpha.rs", alpha), "./src/alpha.rs"),
            "a path with a doubled /": (_entry("src//alpha.rs", alpha), "src//alpha.rs"),
            "a top-level key beside the [[file]] tables": (
                "sync_commit = 'cb26128316'\n" + _entry("src/alpha.rs", alpha),
                "sync_commit",
            ),
            "a file entry that is not a table": ("file = ['src/alpha.rs']\n", "src/alpha.rs"),
        }
        for case, (text, offending) in cases.items():
            with self.subTest(case=case):
                self.record_path.write_text(text)
                with self.assertRaises(RecordError) as caught:
                    load_record(self.record_path)
                self.assertIn(offending or str(self.record_path), str(caught.exception))

    def test_a_record_file_that_does_not_exist_is_refused_naming_its_path(self):
        missing = self.root / "fixture-skill" / "no-such-coverage.toml"
        with self.assertRaises(RecordError) as caught:
            load_record(missing)
        self.assertIn(str(missing), str(caught.exception))


class GateOverAFixtureSkillsTree(unittest.TestCase):
    """coverage_records and gate_failures on a tree of skills written per test.

    Skill `one` lists alpha and shared, skill `two` lists beta and shared,
    skill `three` has no record. Two well-formed decoy records, each listing a
    file that does not exist, sit where the gate must not look: discovering
    either would fail the gate.
    """

    FILES = {
        "src/alpha.rs": "fn alpha() {}\n",
        "src/beta.rs": "fn beta() {}\n",
        "src/shared.rs": "fn shared() {}\n",
    }
    LISTS = {
        "one": ("src/alpha.rs", "src/shared.rs"),
        "two": ("src/beta.rs", "src/shared.rs"),
    }
    DECOYS = (".claude/skills/one/notes/coverage.toml", ".claude/coverage.toml")

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        for rel, text in self.FILES.items():
            (self.root / rel).parent.mkdir(parents=True, exist_ok=True)
            (self.root / rel).write_text(text)
        for skill in ("one", "two", "three"):
            (self.root / ".claude/skills" / skill).mkdir(parents=True)
            (self.root / ".claude/skills" / skill / "SKILL.md").write_text(f"# {skill}\n")
        self.ids = {rel: _git_blob(self.root, rel) for rel in self.FILES}
        for skill in self.LISTS:
            self.write_record(skill, self.ids)
        for decoy in self.DECOYS:
            (self.root / decoy).parent.mkdir(parents=True, exist_ok=True)
            (self.root / decoy).write_text(_entry("src/no-such-file.rs", "0" * 40))

    def record(self, skill):
        return self.root / ".claude/skills" / skill / "coverage.toml"

    def write_record(self, skill, ids):
        self.record(skill).write_text(
            f"# skill {skill}'s fixture coverage record\n\n"
            + "\n".join(_entry(rel, ids[rel]) for rel in self.LISTS[skill])
        )

    def edit_by_one_character(self, rel):
        with open(self.root / rel, "a") as f:
            f.write("x")

    def test_it_finds_each_skill_s_record_and_no_decoy(self):
        self.assertEqual(coverage_records(self.root), (self.record("one"), self.record("two")))

    def test_records_that_agree_with_the_tree_fail_nothing(self):
        self.assertEqual(gate_failures(self.root), ())

    def test_a_change_fails_the_record_that_lists_it_naming_its_skill(self):
        self.edit_by_one_character("src/beta.rs")

        failures = gate_failures(self.root)

        self.assertEqual(len(failures), 1, failures)
        self.assertIn("two/coverage.toml", failures[0])
        self.assertIn("src/beta.rs", failures[0])
        self.assertIn("two/SKILL.md", failures[0])
        self.assertNotIn("one/coverage.toml", failures[0])

        # Re-confirmed: the record takes the new id, and the gate passes.
        self.write_record("two", {**self.ids, "src/beta.rs": _git_blob(self.root, "src/beta.rs")})
        self.assertEqual(gate_failures(self.root), ())

    def test_a_change_to_a_shared_file_fails_every_record_that_lists_it(self):
        self.edit_by_one_character("src/shared.rs")

        failures = gate_failures(self.root)

        self.assertEqual(len(failures), 2, failures)
        for failure, skill in zip(failures, ("one", "two")):
            with self.subTest(skill=skill):
                self.assertIn(f"{skill}/coverage.toml", failure)
                self.assertIn(f"{skill}/SKILL.md", failure)
                self.assertIn("src/shared.rs", failure)

    def test_a_refused_record_does_not_hide_another_record_s_drift(self):
        self.record("one").write_text("[[file]\npath = 'src/alpha.rs'\n")
        self.edit_by_one_character("src/beta.rs")

        failures = gate_failures(self.root)

        self.assertEqual(len(failures), 2, failures)
        refusal, drift = failures
        self.assertIn("one/coverage.toml", refusal)
        self.assertIn("not TOML", refusal)
        self.assertIn("src/beta.rs", drift)
        self.assertIn("two/SKILL.md", drift)

    def test_a_tree_with_no_record_is_a_failure_not_a_pass(self):
        for skill in self.LISTS:
            self.record(skill).unlink()

        failures = gate_failures(self.root)

        self.assertEqual(len(failures), 1, failures)
        self.assertIn(RECORD_GLOB, failures[0])


if __name__ == "__main__":
    unittest.main()
