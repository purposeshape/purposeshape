#!/usr/bin/env python3
"""
test_seed_warm_lane_harness_lib.py — the harness the seed-warm-lane.sh bash
suites share, tests/infra/seed_warm_lane_harness_lib.sh (task 8719).

HarnessLib drives the lib with small bash scripts and a stub seed: the run
helpers refuse to run before init, seed_suite_init reclaims every path it
mints and kills every background pid a suite registers, seed_harness_init needs
an isolated lane root and composes with a suite that owns its own cleanup, and
_exc_code reads the seed's --exit-codes table.

EverySeedSuite pins, for each real suite it discovers by name, that the
suite's prologue arms the lane-isolation detectors: the prologue followed by
nothing is green with all five end-of-suite finalizers reported, and the
prologue followed by one run_helper and one run_helper_real call on a bare-/tmp
lane reds the suite, each finalizer naming its own lane. Only the prologue runs,
so a new satellite is covered in seconds and needs no edit here.

The only time bound is a hang guard on the subprocesses.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_seed_warm_lane_harness_lib.sh.
"""

import itertools
import os
import re
import subprocess
import sys
import tempfile
import unittest
import uuid
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from verify_ledger_env import hermetic_env  # noqa: E402  (imported after sys.path manipulation)

LIB = INFRA_DIR / "seed_warm_lane_harness_lib.sh"
SCRIPTS_DIR = INFRA_DIR.parent.parent / "scripts"

HANG_GUARD_S = 120

HELPER_LANES = "_assert_no_bare_tmp_run_helper_lanes"
HELPER_REAL_LANES = "_assert_no_bare_tmp_run_helper_real_lanes"
FINALIZERS = {
    "assert_shared_trash_litter_detector_live",
    "assert_no_shared_trash_litter",
    "_assert_no_shared_trash_use",
    HELPER_REAL_LANES,
    HELPER_LANES,
}

# An argv the real seed refuses while parsing, so it never touches the lane.
REFUSED_FLAG = "--no-such-flag"

STUB_SEED = """\
#!/usr/bin/env bash
: > "$SEED_MARKER"
if [ "${1:-}" = "--exit-codes" ]; then
    printf '0\\tOK\\tseeded\\n'
    printf '2\\tUSAGE\\tbad command line\\n'
    printf '75\\tLANE_LOCK_CONTENDED\\tanother consumer holds the lane\\n'
fi
"""


def bare_tmp_lane(tag):
    """A lane path directly under /tmp that nothing creates."""
    return f"/tmp/reify-seed-probe-{tag}-{uuid.uuid4().hex}"


def end_of_suite(stdout):
    """{finalizer: (verdict, captured text)} from a suite's `end-of-suite:` lines."""
    verdicts, current = {}, None
    for line in stdout.splitlines():
        match = re.match(r"  (PASS|FAIL): (?:end-of-suite: (\S+))?", line)
        if match:
            current = match.group(2)
            if current:
                verdicts[current] = (match.group(1), "")
        elif current and line.startswith("  | "):
            verdict, text = verdicts[current]
            verdicts[current] = (verdict, text + line[4:] + "\n")
    return verdicts


class _Bash(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="reify-seed-harness-lib.")
        self.addCleanup(self._tmp.cleanup)
        self.base = Path(os.path.realpath(self._tmp.name))
        self.tmpdir = self.base / "tmp"
        self.cwd = self.base / "cwd"
        self.tmpdir.mkdir()
        self.cwd.mkdir()

    def bash(self, *argv, pass_fds=(), **env):
        return subprocess.run(
            ["bash", *argv],
            cwd=self.cwd,
            env=hermetic_env(TMPDIR=str(self.tmpdir), **env),
            capture_output=True,
            text=True,
            timeout=HANG_GUARD_S,
            check=False,
            pass_fds=pass_fds,
        )


class HarnessLib(_Bash):
    def setUp(self):
        super().setUp()
        self.stub_seed = self.base / "stub-seed.sh"
        self.stub_seed.write_text(STUB_SEED)
        self.marker = self.base / "seed-ran"

    def drive(self, body, *args, before_source="", pass_fds=()):
        """Run `body` with `args` as $1..., after sourcing the lib with SCRIPT
        set to the stub seed. `before_source` runs ahead of the source."""
        script = (
            f"set -euo pipefail\n{before_source}\n"
            'source "$LIB"\nSCRIPT="$STUB_SEED"\n' + body
        )
        return self.bash(
            "-c", script, "driver", *args,
            LIB=str(LIB), STUB_SEED=str(self.stub_seed), SEED_MARKER=str(self.marker),
            pass_fds=pass_fds,
        )

    def test_the_run_helpers_refuse_to_run_before_init(self):
        for helper in ("run_helper", "run_helper_real"):
            with self.subTest(helper=helper):
                proc = self.drive(f'{helper} "$1" "$2" --fresh-checkout\necho reached',
                                  str(self.base / "b"), str(self.base / "l"))
                self.assertNotEqual(proc.returncode, 0, f"stdout={proc.stdout!r}")
                self.assertIn("seed_harness_init", proc.stderr)
                self.assertNotIn("reached", proc.stdout)
                self.assertFalse(self.marker.exists(), "the seed ran before init")

    def test_suite_init_reclaims_every_path_it_minted(self):
        names = ["STUB_DIR", "_REAL_STUB_ROOT", "CALLS_FILE", "ERR_FILE", "OUT_FILE", "_LANE_ROOT"]
        proc = self.drive(
            'seed_suite_init reclaim-stem\n'
            'for name in "$@"; do test -e "${!name}"; printf "%s=%s\\n" "$name" "${!name}"; done\n',
            *names,
        )
        self.assertEqual(proc.returncode, 0, f"stdout={proc.stdout!r} stderr={proc.stderr!r}")
        minted = dict(line.split("=", 1) for line in proc.stdout.splitlines())
        self.assertEqual(list(minted), names)
        for name, path in minted.items():
            self.assertFalse(os.path.lexists(path), f"{name}={path} survived the suite")

    def test_suite_init_kills_every_background_pid_a_suite_registered(self):
        # Each child says "up", then blocks until this test closes its stdin, and
        # says "survived" only after that. The trap sends its kill before the
        # driver exits, so a killed child says no more and nothing here is timed.
        stdin_r, stdin_w = os.pipe()
        said_r, said_w = os.pipe()
        ours = [os.fdopen(fd, mode) for fd, mode in
                ((stdin_r, "r"), (stdin_w, "w"), (said_r, "r"), (said_w, "w"))]
        for end in ours:
            self.addCleanup(end.close)
        child_stdin, release, said, child_stdout = ours
        proc = self.drive(
            "seed_suite_init bgpids-stem\n"
            "for _ in 1 2; do\n"
            "    bash -c 'echo up; read -r _ || true; echo survived' "
            '<&"$1" >&"$2" 2>/dev/null &\n'
            '    _BGPIDS+=("$!")\n'
            '    IFS= read -r word <&"$3"; echo "$word"\n'
            "done\n",
            str(stdin_r), str(said_w), str(said_r),
            pass_fds=(stdin_r, said_w, said_r),
        )
        for end in (child_stdin, release, child_stdout):
            end.close()
        self.assertEqual(proc.returncode, 0, f"stdout={proc.stdout!r} stderr={proc.stderr!r}")
        self.assertEqual(proc.stdout, "up\nup\n")
        self.assertEqual(said.read(), "", "a registered child outlived the suite")

    def test_harness_init_refuses_without_an_isolated_lane_root(self):
        proc = self.drive("_TMPDIRS=()\nseed_harness_init\necho reached\n")
        self.assertNotEqual(proc.returncode, 0, f"stdout={proc.stdout!r}")
        self.assertIn("init_isolated_lane_root", proc.stderr)
        self.assertNotIn("reached", proc.stdout)

    def test_harness_init_composes_with_a_suite_that_owns_its_cleanup(self):
        lane = bare_tmp_lane("compose")
        proc = self.drive(
            "init_isolated_lane_root compose-stem\n"
            "seed_harness_init\n"
            'run_helper /nonexistent-base "$1" --fresh-checkout\n'
            "test_summary\n",
            lane,
            before_source=(
                "_TMPDIRS=()\n"
                'cleanup() { for d in "${_TMPDIRS[@]}"; do rm -rf "$d"; done; echo own-trap-ran; }\n'
                "trap cleanup EXIT\n"
            ),
        )
        context = f"stdout={proc.stdout!r} stderr={proc.stderr!r}"
        self.assertEqual(proc.returncode, 1, context)
        self.assertIn("own-trap-ran", proc.stdout.splitlines(), context)
        self.assertTrue(self.marker.exists(), "run_helper never ran the seed")
        verdict, text = end_of_suite(proc.stdout)[HELPER_LANES]
        self.assertEqual(verdict, "FAIL", context)
        self.assertIn(lane, text)
        self.assertEqual(list(self.tmpdir.iterdir()), [], "the suite's own trap left its root")

    def test_exc_code_reads_the_seeds_exit_code_table(self):
        for name, code in (("USAGE", "2"), ("LANE_LOCK_CONTENDED", "75"), ("NO_SUCH_NAME", "")):
            with self.subTest(name=name):
                proc = self.drive('printf "[%s]\\n" "$(_exc_code "$1")"\n', name)
                self.assertEqual(proc.returncode, 0, f"stderr={proc.stderr!r}")
                self.assertEqual(proc.stdout, f"[{code}]\n")


class EverySeedSuite(_Bash):
    INIT_LINE = re.compile(r"^seed_suite_init \S+.*$", re.MULTILINE)

    @classmethod
    def suites(cls):
        """The bash suites; a wrapper of a same-stem .py runs no seed itself."""
        return sorted(
            path
            for path in INFRA_DIR.glob("test_seed_warm_lane*.sh")
            if not path.with_suffix(".py").exists()
        )

    def test_the_real_suites_are_discovered_and_initialised_by_the_harness(self):
        suites = self.suites()
        self.assertTrue(suites, "no seed suite was discovered")
        for suite in suites:
            with self.subTest(suite=suite.name):
                self.assertRegex(suite.read_text(), self.INIT_LINE)

    def probe(self, suite, body):
        """Run `suite`'s own prologue, through its seed_suite_init line, then `body`."""
        text = suite.read_text()
        init = self.INIT_LINE.search(text)
        self.assertIsNotNone(init, f"{suite.name} has no seed_suite_init line")
        tree = Path(tempfile.mkdtemp(dir=self.base, prefix="tree-"))
        infra = tree / "tests" / "infra"
        infra.mkdir(parents=True)
        (tree / "scripts").symlink_to(SCRIPTS_DIR)
        for lib in (INFRA_DIR / "test_helpers.sh", *INFRA_DIR.glob("*_lib.sh")):
            (infra / lib.name).symlink_to(lib)
        probe = infra / suite.name
        probe.write_text(text[: init.end()] + "\n" + body)
        return self.bash(str(probe))

    def test_a_clean_run_reports_every_finalizer_green(self):
        for suite in self.suites():
            with self.subTest(suite=suite.name):
                proc = self.probe(suite, "test_summary\n")
                context = f"stdout={proc.stdout!r} stderr={proc.stderr!r}"
                self.assertEqual(proc.returncode, 0, context)
                verdicts = {fn: v for fn, (v, _) in end_of_suite(proc.stdout).items()}
                self.assertEqual(verdicts, dict.fromkeys(FINALIZERS, "PASS"), context)

    def test_a_bare_tmp_lane_reds_the_suite(self):
        for suite in self.suites():
            with self.subTest(suite=suite.name):
                lanes = {
                    HELPER_LANES: bare_tmp_lane("helper"),
                    HELPER_REAL_LANES: bare_tmp_lane("helper-real"),
                }
                proc = self.probe(
                    suite,
                    f"run_helper /nonexistent-base {lanes[HELPER_LANES]} {REFUSED_FLAG}\n"
                    f"run_helper_real /nonexistent-base {lanes[HELPER_REAL_LANES]} {REFUSED_FLAG}\n"
                    "test_summary\n",
                )
                context = f"stdout={proc.stdout!r} stderr={proc.stderr!r}"
                self.assertEqual(proc.returncode, 1, context)
                verdicts = end_of_suite(proc.stdout)
                red = {fn for fn, (verdict, _) in verdicts.items() if verdict == "FAIL"}
                self.assertEqual(red, set(lanes), context)
                for finalizer, lane in lanes.items():
                    text = verdicts[finalizer][1]
                    named = {other for other in lanes.values() if other in text}
                    self.assertEqual(named, {lane}, f"{finalizer}: {text!r}")
                    self.assertFalse(os.path.lexists(lane), f"{lane} was created")

    def test_no_suites_lane_stem_is_a_prefix_of_anothers(self):
        # test_helpers.sh's litter guard attributes a shared-trash entry to a
        # suite by a prefix test on the lane name, so a prefix stem would red a
        # suite for litter another suite made.
        stems = {}
        for suite in self.suites():
            with self.subTest(suite=suite.name):
                proc = self.probe(suite, 'printf "stem=%s\\n" "$_LANE_LITTER_PREFIX"\n')
                self.assertEqual(proc.returncode, 0, f"stderr={proc.stderr!r}")
                stem = proc.stdout.splitlines()[-1]
                self.assertRegex(stem, r"^stem=\S+$")
                stems[suite.name] = stem[len("stem="):]
        for (one, stem), (other, longer) in itertools.permutations(stems.items(), 2):
            self.assertFalse(
                longer.startswith(stem),
                f"{one}'s lane stem {stem!r} is a prefix of {other}'s {longer!r}",
            )


if __name__ == "__main__":
    unittest.main()
