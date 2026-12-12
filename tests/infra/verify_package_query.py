"""
verify_package_query.py — the one environment a query of the Python verify
package runs in, and the `--print-role-policy` query itself.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it,
and the suites import it via the sys.path idiom.

A query runs `python3 -I -B scripts/verify.py` as a subprocess, never by
importing reify_verify. Its environment is hermetic_env() with every REIFY_*
and DF_* key also removed, so a knob the gate's own verify_env sets cannot
change what the query reports. A suite that needs a knob passes it as an
override.
"""

import json
import subprocess
import sys
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from verify_ledger_env import hermetic_env  # noqa: E402

REPO_ROOT = INFRA_DIR.parents[1]
VERIFY_PY = REPO_ROOT / "scripts" / "verify.py"
HANG_GUARD_SECS = 300


def query_env(**overrides):
    """hermetic_env() without any REIFY_* or DF_* key, then `overrides`."""
    env = {
        k: v
        for k, v in hermetic_env().items()
        if not k.startswith(("REIFY_", "DF_"))
    }
    env.update(overrides)
    return env


def role_policy_records(env):
    """Every JSON record `verify.py --print-role-policy` prints under `env`."""
    proc = subprocess.run(
        [sys.executable, "-I", "-B", str(VERIFY_PY), "--print-role-policy"],
        cwd=REPO_ROOT,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=HANG_GUARD_SECS,
    )
    if proc.returncode != 0:
        raise AssertionError(
            f"verify.py --print-role-policy exited {proc.returncode}:\n{proc.stderr}"
        )
    return [json.loads(line) for line in proc.stdout.splitlines()]
