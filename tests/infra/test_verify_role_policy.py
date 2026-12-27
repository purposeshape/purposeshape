#!/usr/bin/env python3
"""
test_verify_role_policy.py — DA6's reachability rule over every verify role
(S18 η1, task 9103; docs/prds/offline-deep-test-lane.md DA6).

A hung test must be killed BY NAME by its nextest per-test ceiling before the
pass-level `timeout` wall fires exit 124 naming nothing. So a role's binding
wall must exceed each ceiling it runs under by more than the pass takes to
reach the test. Both ceiling tiers of .config/nextest.toml are judged:

- heavy (every atom of REIFY_HEAVY_NEXTEST_FILTER), for each role that runs heavy;
- gate-resident (every other slow-timeout override), for each role that runs
  the non-heavy set.

Which override belongs to which tier, at which ceiling, is classified in
tests/infra/test_nextest_slow_priority.sh (Assertions J and K).

Every role's default profile, walls and heavy partition come from
`python3 -I -B scripts/verify.py --print-role-policy` under the gate's
REIFY_GATE_EXCLUDE_HEAVY=1, queried through tests/infra/verify_package_query.py:
this module never imports reify_verify. run_all.sh discovers `test_*.sh` only;
the gate runs this file through its thin wrapper
tests/infra/test_verify_role_policy.sh.
"""

import dataclasses
import functools
import re
import subprocess
import sys
import tomllib
import unittest
from dataclasses import dataclass
from pathlib import Path
from types import MappingProxyType

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from verify_package_query import (  # noqa: E402
    HANG_GUARD_SECS,
    query_env,
    role_policy_records,
)

REPO_ROOT = INFRA_DIR.parents[1]
NEXTEST_TOML = REPO_ROOT / ".config" / "nextest.toml"
HEAVY_FILTER_LIB = REPO_ROOT / "scripts" / "heavy-test-filter-lib.sh"
ORCH_YAML = REPO_ROOT / "dark-factory-orchestrator.yaml"

# Worst-case seconds from `cargo nextest run` to a test's process start, measured.
# Evidence: docs/notes/heavy-test-per-test-duration-measurement.md.
# Rule and derivation: docs/prds/offline-deep-test-lane.md DA6.
START_OFFSET_BUDGET_SECONDS = 1079

DURATION_RE = re.compile(r"([0-9]+)([smhd]?)")
UNIT_SECONDS = {"": 1, "s": 1, "m": 60, "h": 3600, "d": 86400}


def gate_env(**overrides):
    """The query env under the gate's REIFY_GATE_EXCLUDE_HEAVY=1, then `overrides`."""
    return query_env(**{"REIFY_GATE_EXCLUDE_HEAVY": "1", **overrides})


def duration_seconds(text):
    """Seconds in a timeout(1) duration: digits, then an optional s/m/h/d unit."""
    match = DURATION_RE.fullmatch(text)
    if match is None:
        raise ValueError(f"not a timeout(1) duration: {text!r}")
    count, unit = match.groups()
    return int(count) * UNIT_SECONDS[unit]


@dataclass(frozen=True)
class RoleRow:
    role: str
    profiles: tuple[str, ...]
    walls: tuple[tuple[str, int], ...]
    build_walls: tuple[tuple[str, int], ...]
    list_wall: int
    heavy_partition: str

    @classmethod
    def from_record(cls, record):
        default_profile = record["policy"]["default_profile"]
        if default_profile == "both":
            profiles = ("debug", "release")
        else:
            profiles = (default_profile,)
        walls = tuple(
            sorted(
                (profile, duration_seconds(wall))
                for profile, wall in record["resolved"]["walls"].items()
            )
        )
        # Every profile's pass builds as its own step under its own wall (task 12926), so a
        # None build wall is a report this model cannot sum: refused, never skipped.
        build_walls = tuple(
            sorted(
                (profile, duration_seconds(_reported_wall(record, profile, wall)))
                for profile, wall in record["resolved"]["build_walls"].items()
            )
        )
        return cls(
            record["role"],
            profiles,
            walls,
            build_walls,
            duration_seconds(record["resolved"]["list_wall"]),
            record["resolved"]["heavy_partition"],
        )

    def wall(self, profile):
        return dict(self.walls)[profile]

    def test_slot_walls(self):
        """(label, seconds) of the default profiles' walled steps in the held test slot, in plan
        order: each profile's build, its listing, then its run (task 12926)."""
        build_walls = dict(self.build_walls)
        steps = []
        for profile in self.profiles:
            steps.append((f"{profile} build", build_walls[profile]))
            steps.append((f"{profile} list", self.list_wall))
            steps.append((profile, self.wall(profile)))
        return tuple(steps)

    def binding_wall(self):
        """The first wall to fire ends the run."""
        return min(self.wall(profile) for profile in self.profiles)

    def runs_heavy(self):
        return self.heavy_partition != "excluded"

    def runs_non_heavy(self):
        return self.heavy_partition != "only"


def _reported_wall(record, profile, wall):
    if wall is None:
        raise AssertionError(
            f"role {record['role']!r} reports no build wall for its {profile} pass; every pass "
            "builds under its own wall"
        )
    return wall


def role_rows(**env_overrides):
    records = role_policy_records(gate_env(**env_overrides))
    return tuple(RoleRow.from_record(r) for r in records if r["kind"] == "role")


@functools.cache
def gate_role_rows():
    """The knob-free rows, queried once and shared: RoleRow is frozen."""
    return role_rows()


def normalised_filter(text):
    return " ".join(text.split())


def slow_timeout_ceilings(path):
    """filter -> period × terminate-after for each override carrying both.

    The first block for a filter wins, as it does in nextest.
    """
    with open(path, "rb") as handle:
        overrides = tomllib.load(handle)["profile"]["default"].get("overrides", [])
    ceilings = {}
    for override in overrides:
        slow = override.get("slow-timeout")
        if "filter" in override and isinstance(slow, dict) and "terminate-after" in slow:
            ceilings.setdefault(
                normalised_filter(override["filter"]),
                duration_seconds(slow["period"]) * slow["terminate-after"],
            )
    return ceilings


def heavy_atoms():
    proc = subprocess.run(
        [
            "bash",
            "-c",
            'source "$1"; printf "%s" "$REIFY_HEAVY_NEXTEST_FILTER"',
            "_",
            str(HEAVY_FILTER_LIB),
        ],
        cwd=REPO_ROOT,
        env=query_env(),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=HANG_GUARD_SECS,
    )
    if proc.returncode != 0 or not proc.stdout:
        raise AssertionError(
            f"no REIFY_HEAVY_NEXTEST_FILTER from {HEAVY_FILTER_LIB}:\n{proc.stderr}"
        )
    return tuple(
        normalised_filter(atom.removeprefix("(").removesuffix(")"))
        for atom in proc.stdout.split(" | ")
    )


def tier_ceilings(ceilings, atoms):
    """(heavy, gate_resident): every atom, None when it has no block; every other ceiling."""
    heavy = {atom: ceilings.get(atom) for atom in atoms}
    gate_resident = {f: c for f, c in ceilings.items() if f not in heavy}
    return heavy, gate_resident


def reaches(wall, ceiling, budget):
    """DA6: the wall exceeds the ceiling by more than the start-offset budget."""
    return ceiling is not None and wall - ceiling > budget


@dataclass(frozen=True)
class ReachabilityGap:
    role: str
    profiles: tuple[str, ...]
    binding_wall: int
    filter: str
    ceiling: int | None
    budget: int

    def render(self):
        ceiling = "no slow-timeout block" if self.ceiling is None else f"{self.ceiling}s"
        return (
            f"role {self.role!r} (profiles {'+'.join(self.profiles)}, binding wall "
            f"{self.binding_wall}s) cannot reach [{self.filter}] (ceiling {ceiling}): "
            f"the wall must exceed the ceiling by more than the {self.budget}s "
            f"start-offset budget (DA6)"
        )


def reachability_gaps(rows, tier, runs_tier, budget):
    return [
        ReachabilityGap(row.role, row.profiles, row.binding_wall(), filter_, ceiling, budget)
        for row in rows
        if runs_tier(row)
        for filter_, ceiling in tier.items()
        if not reaches(row.binding_wall(), ceiling, budget)
    ]


def rendered(gaps):
    return "".join(f"\n{gap.render()}" for gap in gaps)


def gap_roles(gaps):
    return {gap.role for gap in gaps}


def merge_row(rows):
    for row in rows:
        if row.role == "merge":
            return row
    raise AssertionError(f"no merge role among {sorted(row.role for row in rows)}")


def outer_wall_seconds(path, key):
    """The top-level yaml `key`. Stdlib has no YAML parser, so it is read by the
    anchored line test_merge_verify_cold_outer_timeout.sh also uses."""
    line = re.compile(rf"^{re.escape(key)}:[ \t]*([0-9]+)[ \t]*$", re.MULTILINE)
    matches = line.findall(Path(path).read_text())
    if len(matches) != 1:
        raise AssertionError(f"{path}: want one top-level {key} line, found {len(matches)}")
    return int(matches[0])


@dataclass(frozen=True)
class MergeOuterWallShortfall:
    walls: tuple[tuple[str, int], ...]
    outer: int

    def render(self):
        passes = " + ".join(f"{label} {seconds}s" for label, seconds in self.walls)
        total = sum(seconds for _, seconds in self.walls)
        return (
            f"merge outer wall ({self.outer}s, merge_verify_cold_command_timeout_secs) is below "
            f"the merge role's default-profile test-slot walls ({passes} = {total}s), so it can fire "
            f"before the last pass reaches its own wall"
        )


def merge_outer_wall_shortfall(rows, outer):
    walls = merge_row(rows).test_slot_walls()
    if outer >= sum(seconds for _, seconds in walls):
        return None
    return MergeOuterWallShortfall(walls, outer)


@functools.cache
def real_tiers():
    """(heavy, gate_resident) of the real tree, read once and shared read-only."""
    heavy, gate_resident = tier_ceilings(slow_timeout_ceilings(NEXTEST_TOML), heavy_atoms())
    return MappingProxyType(heavy), MappingProxyType(gate_resident)


class TestHeavyReachability(unittest.TestCase):
    """Assertion L: every heavy-running role reaches every heavy ceiling."""

    @classmethod
    def setUpClass(cls):
        cls.rows = gate_role_rows()
        cls.heavy, _ = real_tiers()

    def test_floors(self):
        self.assertGreaterEqual(len(self.heavy), 1)
        self.assertTrue(any(row.runs_heavy() for row in self.rows))

    def test_every_heavy_running_role_reaches_every_heavy_ceiling(self):
        gaps = reachability_gaps(
            self.rows, self.heavy, RoleRow.runs_heavy, START_OFFSET_BUDGET_SECONDS
        )
        self.assertEqual(gaps, [], rendered(gaps))


class TestGateResidentReachability(unittest.TestCase):
    """K's reachability conjunct: every non-heavy-running role reaches every gate-resident ceiling."""

    @classmethod
    def setUpClass(cls):
        cls.rows = gate_role_rows()
        _, cls.gate_resident = real_tiers()

    def test_floors(self):
        self.assertGreaterEqual(len(self.gate_resident), 1)
        self.assertTrue(any(row.runs_non_heavy() for row in self.rows))

    def test_every_non_heavy_running_role_reaches_every_gate_resident_ceiling(self):
        gaps = reachability_gaps(
            self.rows, self.gate_resident, RoleRow.runs_non_heavy, START_OFFSET_BUDGET_SECONDS
        )
        self.assertEqual(gaps, [], rendered(gaps))


class TestMergeOuterWall(unittest.TestCase):
    """The merge outer wall covers the merge role's default-profile test-slot walls (formerly T10).

    A NECESSARY-CONDITION lower bound, not a worst-case sum, over a subset: the walls
    of the default profiles' passes in the held test slot, each pass's own build step
    included. The model: the merge_verify_cold_command_timeout_secs comment block in
    dark-factory-orchestrator.yaml.
    """

    @classmethod
    def setUpClass(cls):
        cls.rows = gate_role_rows()

    def test_floor(self):
        self.assertTrue(merge_row(self.rows).profiles)

    def test_outer_wall_covers_the_default_profiles_test_slot_walls(self):
        outer = outer_wall_seconds(ORCH_YAML, "merge_verify_cold_command_timeout_secs")
        shortfall = merge_outer_wall_shortfall(self.rows, outer)
        self.assertIsNone(shortfall, shortfall and shortfall.render())


class TestTaskColdWall(unittest.TestCase):
    """A cold non-merge verify gets at least the warm wall. The key must be present:
    dark-factory's defaults.yaml supplies a value when dark-factory-orchestrator.yaml
    leaves it out."""

    def test_a_cold_verify_gets_at_least_the_warm_wall(self):
        warm = outer_wall_seconds(ORCH_YAML, "verify_command_timeout_secs")
        cold = outer_wall_seconds(ORCH_YAML, "verify_cold_command_timeout_secs")
        self.assertGreaterEqual(
            cold,
            warm,
            f"verify_cold_command_timeout_secs ({cold}s) is below verify_command_timeout_secs "
            f"({warm}s), but a cold verify has the most to build",
        )


class TestCheckersDiscriminate(unittest.TestCase):
    """Non-vacuity: each checker rejects a drift at its exact boundary and accepts
    one second past it."""

    @classmethod
    def setUpClass(cls):
        cls.rows = gate_role_rows()
        cls.heavy, cls.gate_resident = real_tiers()
        cls.max_heavy = max(cls.heavy.values())
        cls.max_gate_resident = max(cls.gate_resident.values())
        cls.outer = outer_wall_seconds(ORCH_YAML, "merge_verify_cold_command_timeout_secs")

    def debug_wall_rows(self, seconds):
        """Rows with every debug wall at `seconds`, witnessed: a bad knob falls back silently."""
        rows = role_rows(REIFY_VERIFY_TEST_TIMEOUT=f"{seconds}s")
        for row in rows:
            self.assertEqual(row.wall("debug"), seconds, row.role)
        return rows

    def debug_bound_roles(self, rows, runs_tier):
        roles = {row.role for row in rows if runs_tier(row) and "debug" in row.profiles}
        self.assertTrue(roles)
        return roles

    def heavy_gaps(self, rows, tier):
        return reachability_gaps(rows, tier, RoleRow.runs_heavy, START_OFFSET_BUDGET_SECONDS)

    def gate_resident_gaps(self, rows):
        return reachability_gaps(
            rows, self.gate_resident, RoleRow.runs_non_heavy, START_OFFSET_BUDGET_SECONDS
        )

    def test_heavy_wall_at_the_ceiling(self):
        rows = self.debug_wall_rows(self.max_heavy)
        expected = self.debug_bound_roles(rows, RoleRow.runs_heavy)
        self.assertEqual(gap_roles(self.heavy_gaps(rows, self.heavy)), expected)

    def test_heavy_wall_exceeding_the_ceiling_by_exactly_the_budget(self):
        rows = self.debug_wall_rows(self.max_heavy + START_OFFSET_BUDGET_SECONDS)
        expected = self.debug_bound_roles(rows, RoleRow.runs_heavy)
        self.assertEqual(gap_roles(self.heavy_gaps(rows, self.heavy)), expected)

    def test_heavy_wall_one_second_past_the_boundary(self):
        rows = self.debug_wall_rows(self.max_heavy + START_OFFSET_BUDGET_SECONDS + 1)
        gaps = self.heavy_gaps(rows, self.heavy)
        self.assertEqual(gaps, [], rendered(gaps))

    def test_profile_derivation_is_load_bearing(self):
        rows = self.debug_wall_rows(self.max_heavy)
        debug_bound = self.debug_bound_roles(rows, RoleRow.runs_heavy)
        self.assertEqual(gap_roles(self.heavy_gaps(rows, self.heavy)), debug_bound, "premise")
        release_only = [
            dataclasses.replace(row, profiles=("release",)) for row in rows if row.role in debug_bound
        ]
        gaps = self.heavy_gaps(release_only, self.heavy)
        self.assertEqual(gaps, [], rendered(gaps))

    def test_an_atom_without_a_ceiling_fails_closed(self):
        missing = next(iter(self.heavy))
        gaps = self.heavy_gaps(self.rows, {**self.heavy, missing: None})
        closed = {(gap.role, gap.ceiling) for gap in gaps if gap.filter == missing}
        self.assertEqual(closed, {(row.role, None) for row in self.rows if row.runs_heavy()})

    def test_gate_resident_wall_exceeding_the_ceiling_by_exactly_the_budget(self):
        rows = self.debug_wall_rows(self.max_gate_resident + START_OFFSET_BUDGET_SECONDS)
        expected = self.debug_bound_roles(rows, RoleRow.runs_non_heavy)
        self.assertEqual(gap_roles(self.gate_resident_gaps(rows)), expected)

    def test_gate_resident_wall_one_second_past_the_boundary(self):
        rows = self.debug_wall_rows(self.max_gate_resident + START_OFFSET_BUDGET_SECONDS + 1)
        gaps = self.gate_resident_gaps(rows)
        self.assertEqual(gaps, [], rendered(gaps))

    def merge_rows(self, knob, seconds, field, profile=None):
        """Rows with `knob` at `seconds`, witnessed on the merge role: only its own walls move."""
        rows = role_rows(**{knob: f"{seconds}s"})
        default, moved = merge_row(self.rows), merge_row(rows)
        if profile is None:
            expected = dataclasses.replace(default, **{field: seconds})
        else:
            expected = dataclasses.replace(
                default, **{field: tuple(sorted({**dict(getattr(default, field)), profile: seconds}.items()))}
            )
        self.assertEqual(moved, expected)
        return rows

    def filling(self, labels):
        """The wall one knob sets for the chain steps named `labels` when every other wall of the merge
        test-slot chain keeps its default and the chain sums to the outer wall: exactly, or for a wall
        the chain counts N times, the largest whole share that does not pass it."""
        merge = merge_row(self.rows)
        self.assertEqual(merge.profiles, ("debug", "release"))
        chain = merge.test_slot_walls()
        self.assertTrue(labels <= {name for name, _ in chain}, f"premise: {sorted(labels)} in {chain}")
        others = sum(seconds for name, seconds in chain if name not in labels)
        return (self.outer - others) // len(labels)

    def assert_boundary(self, knob, labels, field, profile=None):
        seconds = self.filling(labels)
        rows = self.merge_rows(knob, seconds, field, profile)
        shortfall = merge_outer_wall_shortfall(rows, self.outer)
        self.assertIsNone(shortfall, shortfall and shortfall.render())
        past = self.merge_rows(knob, seconds + 1, field, profile)
        self.assertIsNotNone(merge_outer_wall_shortfall(past, self.outer))

    def test_merge_release_run_wall_at_and_one_second_past_the_outer_wall(self):
        self.assert_boundary("REIFY_VERIFY_TEST_TIMEOUT_RELEASE", {"release"}, "walls", "release")

    def test_merge_debug_build_wall_at_and_one_second_past_the_outer_wall(self):
        self.assert_boundary("REIFY_VERIFY_TEST_BUILD_TIMEOUT", {"debug build"}, "build_walls", "debug")

    def test_merge_release_build_wall_at_and_one_second_past_the_outer_wall(self):
        self.assert_boundary(
            "REIFY_VERIFY_TEST_BUILD_TIMEOUT_RELEASE", {"release build"}, "build_walls", "release"
        )

    def test_merge_list_wall_counted_once_per_profile_at_and_one_second_past_the_outer_wall(self):
        self.assert_boundary("REIFY_VERIFY_TEST_LIST_TIMEOUT", {"debug list", "release list"}, "list_wall")

if __name__ == "__main__":
    unittest.main(verbosity=2)
