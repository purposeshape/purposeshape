#!/usr/bin/env python3
"""
test_verify_sandbox_inventory.py — the verify sandbox builder,
copy_list_preflight_lib.sh's copy_verify_sandbox, and the inventory it copies
(S18 ι, task 9108; PRD docs/prds/v0_6/verify-structured-plan-and-role-table.md
§5 B4, §10 ι).

- TestInventory: the inventory is exactly the planner's declaration
  (`verify.py --print-gates`), the source closure of every bash script it
  lists, the residual data files those libs read, and every tracked
  Cargo.toml, whose scope classes the plan reads; copy_verify_sandbox
  copies that set, reds naming any path its checkout lacks without copying
  anything (or, when a planner module is the missing path, reds because
  --print-gates cannot run), refuses an empty <dest>, and picks up a newly
  sourced lib with no list edit. Every path it lists takes the full gate
  (`verify-pipeline-guard.sh requires-full-gate` exits 0), since an edit to
  any of them changes what the plan runs. Cases that vary the checkout
  relocate a copy of the lib into a synthetic tree, because the lib copies
  from the checkout it lives in.
- TestPlanParity (B4): a sandbox renders a `--scope all` plan byte-identical
  to the checkout's own.
- TestBuildersWired: every suite in SANDBOX_BUILDER_SUITES lays down its
  sandbox through copy_verify_sandbox, proven by a phantom inventory path
  (REIFY_COPY_LIST_PREFLIGHT_INJECT_PHANTOM) that copy_verify_sandbox alone
  reports, red by name.

The lib is reached only through its public functions, as `bash -c` children.
Every child runs under hermetic_env() with the sandbox knobs below removed.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_sandbox_inventory.sh.
"""

import posixpath
import shutil
import subprocess
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from verify_ledger_env import hermetic_env  # noqa: E402

REPO_ROOT = INFRA_DIR.parents[1]
LIB_REL = Path("tests/infra/copy_list_preflight_lib.sh")
REPO_LIB = REPO_ROOT / LIB_REL

# A child must not inherit a knob that changes a plan's crate set or plants a
# phantom inventory path.
SANDBOX_KNOBS = ("REIFY_AFFECTED_CRATES_OVERRIDE", "REIFY_COPY_LIST_PREFLIGHT_INJECT_PHANTOM")

# Data files a bash lib reads that neither --print-gates nor a source
# closure reaches.
DECLARED_DATA = frozenset(
    {
        "scripts/occt-touching-crates.txt",
        "scripts/release-sensitive-crates.txt",
        ".config/nextest.toml",
    }
)

ROOT_MANIFEST = "Cargo.toml"

PRINT_GATES_ARGV = ("/usr/bin/python3", "-I", "-B", "scripts/verify.py", "--print-gates")
PRINT_GATES_FAILED = "copy_verify_sandbox: --print-gates failed"
GUARD = "scripts/verify-pipeline-guard.sh"
GUARD_PROBES = 8
# A namespace-package import survives a missing __init__.py, so the planner
# still runs without it and the copy reds it by name.
PACKAGE_INIT = "scripts/reify_verify/__init__.py"

PLAN_ARGV = (
    "bash",
    "scripts/verify.sh",
    "all",
    "--profile",
    "debug",
    "--scope",
    "all",
    "--include-infra",
    "--print-plan",
)

# The merge role plans the run_all.sh leaf; a task-role plan carries only the
# selective infra subset, which a --scope all run leaves empty.
PLAN_ROLE = "merge"

# The suites that build a verify sandbox; each must build it through
# copy_verify_sandbox. test_infra_git_env_isolation.sh,
# test_verify_gate_exclude_heavy.sh and test_tree_sitter_pipeline.sh build
# theirs after most of their cases, so probing them would cost whole runs.
SANDBOX_BUILDER_SUITES = (
    "tests/infra/test_verify_scope.sh",
    "tests/infra/test_verify_scope_branch.sh",
    "tests/infra/test_verify_scope_narrowing.sh",
    "tests/infra/test_verify_scope_infra_map.sh",
    "tests/infra/test_verify_scope_gui_vitest.sh",
    "tests/infra/test_verify_throughput.sh",
    "tests/infra/test_scope_boundary.sh",
    "tests/infra/test_verify_release_delta_skip.sh",
    "tests/infra/test_run_all_tiering.sh",
    "tests/infra/test_verify_gui_feature_check.sh",
    "tests/infra/test_verify_gui_feature_test_pass.sh",
    "tests/infra/test_verify_ld_library_path_scope.sh",
)
PHANTOM_LIB = "__never_copied__.sh"
PHANTOM_SIGNATURE = f"copy_verify_sandbox: missing inventory file scripts/{PHANTOM_LIB}"
OUTPUT_TAIL_LINES = 30

PROBE_LIB = "zzz_sandbox_probe.sh"
PROBE_SOURCE_LINE = (
    'source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/' + PROBE_LIB + '"\n'
)


def sandbox_env(**overrides):
    """hermetic_env() without SANDBOX_KNOBS, then `overrides`."""
    env = hermetic_env()
    for knob in SANDBOX_KNOBS:
        env.pop(knob, None)
    env.update(overrides)
    return env


def run(argv, *, cwd, env=None):
    return subprocess.run(
        list(argv),
        cwd=cwd,
        env=env or sandbox_env(),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
    )


def call_lib(lib, function, *args, cwd):
    """Source `lib` in a fresh bash and call `function` with `args`."""
    return run(
        ["bash", "-c", 'source "$1"; shift; "$@"', "_", str(lib), function, *args],
        cwd=cwd,
    )


def describe(proc):
    return f"rc={proc.returncode}\nstdout:\n{proc.stdout}\nstderr:\n{proc.stderr}"


# The tree modules outside the package that the package imports (scope.py, testcounts.py,
# builtinputs.py).
IMPORTED_TREE_MODULES = frozenset(
    {"scripts/reify_path_attribution.py", "scripts/verify_events_lib.py", "scripts/cargo_depinfo.py"}
)

# Package modules that no other module of the planner imports: only
# scripts/describe-test-programs.py does (task 12928). With one omitted,
# --print-gates neither lists it nor imports anything that needs it, so the
# sandbox builds whole without it; nothing in a sandbox runs that script.
DESCRIBE_ONLY_MODULES = frozenset({"scripts/reify_verify/builtinputs.py"})


def planner_modules(root):
    """verify.py and every module of its package in the checkout at `root`."""
    package = root / "scripts" / "reify_verify"
    return {"scripts/verify.py"} | {
        path.relative_to(root).as_posix() for path in package.glob("*.py")
    }


def tracked_manifests():
    """Every Cargo.toml git tracks in this checkout."""
    proc = run(["git", "ls-files", "--", ROOT_MANIFEST, f"*/{ROOT_MANIFEST}"], cwd=REPO_ROOT)
    if proc.returncode != 0 or not proc.stdout:
        raise RuntimeError(f"git ls-files listed no manifest\n{describe(proc)}")
    return set(proc.stdout.splitlines())


def unscoped_env():
    """sandbox_env() without any REIFY_* or DF_* variable."""
    return {
        k: v for k, v in sandbox_env().items() if not k.startswith(("REIFY_", "DF_"))
    }


class SandboxTestCase(unittest.TestCase):
    def make_tmpdir(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        return Path(tmp.name)

    def inventory(self, lib):
        proc = call_lib(lib, "verify_sandbox_inventory", cwd=self.make_tmpdir())
        self.assertEqual(proc.returncode, 0, describe(proc))
        lines = proc.stdout.splitlines()
        self.assertTrue(lines, f"verify_sandbox_inventory printed nothing\n{describe(proc)}")
        return lines

    def copy_sandbox(self, lib, dest):
        return call_lib(lib, "copy_verify_sandbox", str(dest), cwd=self.make_tmpdir())


class TestInventory(SandboxTestCase):
    def setUp(self):
        self.repo_inventory = self.inventory(REPO_LIB)

    def synthetic_root(self, omit=None):
        """A checkout holding a relocated copy of the lib and every inventory path but `omit`."""
        root = self.make_tmpdir()
        lib = root / LIB_REL
        lib.parent.mkdir(parents=True)
        shutil.copyfile(REPO_LIB, lib)
        for rel in self.repo_inventory:
            if rel == omit:
                continue
            target = root / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(REPO_ROOT / rel, target)
        return root

    def source_closure(self, script):
        """`<dir>/<lib>` for every lib derive_source_closure reaches from `script`."""
        directory, entry = posixpath.split(script)
        closure = call_lib(
            REPO_LIB,
            "derive_source_closure",
            str(REPO_ROOT / directory),
            entry,
            cwd=self.make_tmpdir(),
        )
        self.assertEqual(closure.returncode, 0, describe(closure))
        return {f"{directory}/{lib}" for lib in closure.stdout.split()}

    def test_inventory_names_closure_and_declared_data(self):
        gates = run(PRINT_GATES_ARGV, cwd=REPO_ROOT, env=unscoped_env())
        self.assertEqual(gates.returncode, 0, describe(gates))
        declared = {line for line in gates.stdout.splitlines() if line.strip()}
        self.assertTrue(declared, f"--print-gates printed nothing\n{describe(gates)}")
        closures = set()
        for script in sorted(rel for rel in declared if rel.endswith(".sh")):
            closures |= self.source_closure(script)
        self.assertTrue(closures - declared, "no source closure reached a lib --print-gates omits")
        expected = declared | closures | DECLARED_DATA | tracked_manifests()

        listed = set(self.repo_inventory)
        self.assertEqual(
            listed,
            expected,
            f"missing: {sorted(expected - listed)}; extra: {sorted(listed - expected)}",
        )
        for module in sorted(planner_modules(REPO_ROOT)):
            with self.subTest(planner_module=module):
                self.assertIn(module, listed)
        absent = sorted(rel for rel in listed if not (REPO_ROOT / rel).is_file())
        self.assertEqual(absent, [], "inventory paths absent from the checkout")

    def test_every_inventory_path_takes_the_full_gate(self):
        def verdict(rel):
            return rel, run(["bash", GUARD, "requires-full-gate", rel], cwd=REPO_ROOT, env=unscoped_env())

        with ThreadPoolExecutor(max_workers=GUARD_PROBES) as pool:
            verdicts = dict(pool.map(verdict, self.repo_inventory))
        for rel, proc in verdicts.items():
            self.assertIn(proc.returncode, (0, 1), f"{GUARD} requires-full-gate {rel}\n{describe(proc)}")
        fast_path = sorted(rel for rel, proc in verdicts.items() if proc.returncode == 1)
        self.assertEqual(
            fast_path,
            [],
            "the plan needs these files, yet an edit to one alone takes the config fast path; "
            "give each a scripts/verify-pipeline-paths.txt row",
        )

    def test_complete_root_copies_every_inventory_path(self):
        root = self.synthetic_root()
        dest = self.make_tmpdir() / "sandbox"
        proc = self.copy_sandbox(root / LIB_REL, dest)
        self.assertEqual(proc.returncode, 0, describe(proc))
        for rel in self.repo_inventory:
            with self.subTest(path=rel):
                self.assertTrue((dest / rel).is_file(), f"{rel} not copied")
                self.assertEqual((dest / rel).read_bytes(), (root / rel).read_bytes())
        verify = dest / "scripts" / "verify.sh"
        self.assertTrue(verify.stat().st_mode & 0o111, "scripts/verify.sh is not executable")

    def test_each_missing_inventory_path_reds_by_name_before_copying(self):
        unimportable = (planner_modules(REPO_ROOT) | IMPORTED_TREE_MODULES) - {PACKAGE_INIT}
        # Every member manifest is read by one loop, so one stands for all of them.
        members = sorted(tracked_manifests() - {ROOT_MANIFEST})
        for rel in sorted({*self.repo_inventory, ROOT_MANIFEST, members[0]} - set(members[1:])):
            with self.subTest(path=rel):
                root = self.synthetic_root(omit=rel)
                dest = self.make_tmpdir() / "sandbox"
                proc = self.copy_sandbox(root / LIB_REL, dest)
                if rel in DESCRIBE_ONLY_MODULES:
                    self.assertEqual(proc.returncode, 0, describe(proc))
                    self.assertFalse((dest / rel).exists(), describe(proc))
                    continue
                self.assertNotEqual(proc.returncode, 0, describe(proc))
                if rel in unimportable:
                    self.assertTrue(
                        any(line.startswith(PRINT_GATES_FAILED) for line in proc.stderr.splitlines()),
                        describe(proc),
                    )
                else:
                    self.assertIn(rel, proc.stderr, describe(proc))
                self.assertFalse(dest.exists(), f"a partial sandbox was copied\n{describe(proc)}")

    def test_empty_dest_is_a_usage_error(self):
        for args in ((), ("",)):
            with self.subTest(args=args):
                proc = call_lib(REPO_LIB, "copy_verify_sandbox", *args, cwd=self.make_tmpdir())
                self.assertEqual(proc.returncode, 2, describe(proc))
                self.assertIn("copy_verify_sandbox: usage:", proc.stderr, describe(proc))

    def test_newly_sourced_lib_is_copied_without_a_list_edit(self):
        root = self.synthetic_root()
        event_log = root / "scripts" / "lib_event_log.sh"
        text = event_log.read_text()
        event_log.write_text(text + ("" if text.endswith("\n") else "\n") + PROBE_SOURCE_LINE)
        (root / "scripts" / PROBE_LIB).write_text("# sourced by lib_event_log.sh\n")

        dest = self.make_tmpdir() / "sandbox"
        proc = self.copy_sandbox(root / LIB_REL, dest)
        self.assertEqual(proc.returncode, 0, describe(proc))
        self.assertTrue((dest / "scripts" / PROBE_LIB).is_file(), f"{PROBE_LIB} not copied")


class TestPlanParity(SandboxTestCase):
    def test_sandbox_renders_the_repo_plan(self):
        sandbox = self.make_tmpdir() / "sandbox"
        built = self.copy_sandbox(REPO_LIB, sandbox)
        self.assertEqual(built.returncode, 0, describe(built))
        init = run(["git", "init", "-q", str(sandbox)], cwd=sandbox)
        self.assertEqual(init.returncode, 0, describe(init))

        env = sandbox_env(DF_VERIFY_ROLE=PLAN_ROLE, REIFY_RELEASE_DELTA_SKIP="0")
        repo = run(PLAN_ARGV, cwd=REPO_ROOT, env=env)
        copy = run(PLAN_ARGV, cwd=sandbox, env=env)

        self.assertTrue(repo.stdout, f"the checkout printed no plan\n{describe(repo)}")
        self.assertTrue(
            any("tests/infra/run_all.sh" in line for line in repo.stdout.splitlines()),
            f"the checkout's plan carries no run_all.sh leaf\n{describe(repo)}",
        )
        self.assertEqual(
            (copy.returncode, copy.stdout, copy.stderr),
            (repo.returncode, repo.stdout, repo.stderr),
            "the sandbox's plan differs from the checkout's",
        )


class TestBuildersWired(unittest.TestCase):
    """A phantom inventory path reds every builder by name.

    Only copy_verify_sandbox prints PHANTOM_SIGNATURE, so a suite that copies
    its sandbox by hand cannot print it, whatever else it calls. Exit-code-only
    is a weak proxy: an unrelated failure would also exit non-zero. An unwired
    suite runs to completion and exits 0, failing the rc check.
    """

    def test_each_builder_builds_through_copy_verify_sandbox(self):
        env = sandbox_env(REIFY_COPY_LIST_PREFLIGHT_INJECT_PHANTOM=PHANTOM_LIB)
        for suite in SANDBOX_BUILDER_SUITES:
            with self.subTest(suite=suite):
                proc = subprocess.run(
                    ["bash", str(REPO_ROOT / suite)],
                    cwd=REPO_ROOT,
                    env=env,
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.STDOUT,
                    text=True,
                )
                tail = "\n".join(proc.stdout.splitlines()[-OUTPUT_TAIL_LINES:])
                self.assertNotEqual(
                    proc.returncode,
                    0,
                    f"{suite} exited 0 with {PHANTOM_LIB} injected: it does not build "
                    f"its sandbox through copy_verify_sandbox\n{tail}",
                )
                self.assertIn(
                    PHANTOM_SIGNATURE,
                    proc.stdout,
                    f"{suite} exited {proc.returncode} but never printed "
                    f"'{PHANTOM_SIGNATURE}': the red did not come from copy_verify_sandbox\n{tail}",
                )


if __name__ == "__main__":
    unittest.main()
