"""
run_all_lib_probe.py — the hermetic probe the run_all lib suites share
(task 8689): it calls one lib that tests/infra/run_all.sh sources, alone.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it,
and the suites import it via the sys.path idiom. Its callers are
test_run_all_output_lib.py, test_run_all_flaky_ledger_lib.py and
test_run_all_content_skip_lib.py. test_warm_lane_pool_harness_lib.py borrows
run_lib for warm_lane_pool_harness_lib.sh, a lib run_all.sh does not source.

The probe IS the "no lib reads a run_all.sh global" check. Each call runs a
fresh `bash --noprofile --norc` that sources ONLY the lib under
`set -euo pipefail`, in an environment holding none of run_all.sh's knobs or
shell-variable names, and calls the lib's functions with arguments. A read of
a variable only run_all.sh assigns (INFRA_DIR, SCRIPT_DIR, _RA_INBOUND_ROLE,
_RA_RUN_ID, _H2_*, ...) on an exercised path is then an unbound-variable abort,
not a silent empty string.
"""

import subprocess
import sys
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from verify_ledger_env import hermetic_env  # noqa: E402  (imported after sys.path manipulation)

# A hang guard only: no assertion reads elapsed time.
HANG_GUARD_S = 60

# Variables run_all.sh assigns at top level. None may reach a probe from the
# environment, or a lib reading one would pass the set -u check unnoticed.
_RUN_ALL_SHELL_NAMES = frozenset({"INFRA_DIR", "SCRIPT_DIR", "SCOPE"})
_RUN_ALL_SHELL_PREFIXES = ("_RA_", "_ra_", "_H2_", "_h2_")
# What the probe's own bash must not read at startup: a non-interactive bash
# sources $BASH_ENV whatever --norc says.
_STARTUP_FILE_VARS = frozenset({"BASH_ENV", "ENV"})


def lib_env(**overrides):
    """hermetic_env() minus every run_all knob and shell-variable name, then `overrides`."""
    env = {
        k: v
        for k, v in hermetic_env().items()
        if not k.startswith(("REIFY_RUN_ALL_", "RUN_ALL_"))
        and not k.startswith(_RUN_ALL_SHELL_PREFIXES)
        and k not in _RUN_ALL_SHELL_NAMES
        and k not in _STARTUP_FILE_VARS
    }
    env.update(overrides)
    return env


def fixture_git(repo, *args, **env):
    """`git -C repo args` for a fixture repo: hooks off, its own identity, no signing.

    Runs under lib_env(**env), raises on failure, returns stdout.
    """
    return subprocess.run(
        ["git", "-C", str(repo),
         "-c", "core.hooksPath=/dev/null",
         "-c", "commit.gpgsign=false",
         "-c", "user.name=run-all-lib-probe",
         "-c", "user.email=run-all-lib-probe@example.invalid",
         *map(str, args)],
        env=lib_env(**env),
        capture_output=True,
        text=True,
        timeout=HANG_GUARD_S,
        check=True,
    ).stdout


def run_lib(lib, body, *args, cwd=None, stdin=None, **env):
    """Source `lib` in a fresh strict bash and run `body`, with `args` as $1...

    Returns the CompletedProcess (text, both streams captured, never raises on
    a non-zero exit). `env` are extra environment overrides; `stdin` is text
    fed to the body.
    """
    return subprocess.run(
        ["bash", "--noprofile", "--norc", "-c",
         'set -euo pipefail; source "$1"; shift; ' + body,
         "_", str(lib), *map(str, args)],
        env=lib_env(**env),
        cwd=None if cwd is None else str(cwd),
        input=stdin,
        capture_output=True,
        text=True,
        timeout=HANG_GUARD_S,
        check=False,
    )
