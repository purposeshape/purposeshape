"""
run_all_fixture.py — the environment for running the real tests/infra/run_all.sh
on a tempdir fixture INFRA_DIR.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it,
and the suites import it via the sys.path idiom.

The gate runs every infra suite as a run_all.sh member, so a suite inherits the
outer run's REIFY_RUN_ALL_* knobs, and each one would change which path,
members or budgets the fixture run takes. run_all_env drops every one of them,
so a knob added to run_all.sh later needs no edit here. It then points the
fixture run at state of its own: a private pool lock and flaky ledger, and
the PSI gate off. A fixture member takes its bucket from its own
`# run-all-bucket:` line, which write_member stamps through the lib.
"""

import stat
import subprocess
from pathlib import Path

from verify_ledger_env import hermetic_env

CLASSIFICATION_LIB = Path(__file__).resolve().parent / "run-all-classification-lib.sh"


def write_executable(path, text):
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def write_member(path, bucket, text):
    """write_executable, then stamp `bucket` through the lib's classification_stamp_bucket.

    The pragma grammar lives in run-all-classification-lib.sh alone, so this
    never spells the line. Raises subprocess.CalledProcessError when the lib
    refuses (an unknown bucket, a pragma already in the window).
    """
    write_executable(path, text)
    subprocess.run(
        ["bash", "--noprofile", "--norc", "-c",
         'set -euo pipefail; source "$1"; classification_stamp_bucket "$2" "$3"',
         "_", str(CLASSIFICATION_LIB), bucket, str(path)],
        env=hermetic_env(),
        capture_output=True,
        text=True,
        timeout=60,
        check=True,
    )


def run_all_env(root, **overrides):
    """hermetic_env() without REIFY_RUN_ALL_*, pointed at <root>'s private state, then `overrides`."""
    env = {k: v for k, v in hermetic_env().items() if not k.startswith("REIFY_RUN_ALL_")}
    env.update(
        REIFY_RUN_ALL_POOL_LOCK=str(Path(root) / "pool.lock"),
        REIFY_RUN_ALL_POOL_PSI_DISABLE="1",
        REIFY_RUN_ALL_FLAKY_LEDGER=str(Path(root) / "flaky-ledger.jsonl"),
    )
    env.update(overrides)
    return env
