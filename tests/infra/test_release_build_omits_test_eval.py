#!/usr/bin/env python3
"""A shipped (non-test) `reify` build reports the test-only @test_eval unknown.

Every SCHEMAS entry in a non-test build names an annotation a user may write.
@test_eval exists only to drive the materialization-time evaluation path in
tests, so it is compiled in only under cfg(test) or reify-compiler's
test-support feature, and a shipped binary must treat it like any other
unregistered annotation: a warning, exit 0.

The opposite direction (the test build accepts it) is pinned by
crates/reify-cli/tests/harness_cli/cli_test_eval_annotation.rs on the same
fixture.

Binary: a non-empty REIFY_BIN is the operator's handoff of a non-test build
and is used verbatim. Otherwise scripts/reify-bin-freshness.sh decides, and
only target/release/reify is used: the merge gate pre-builds it with
`cargo build --release -p reify-cli`, which activates no dev-dependencies. A
debug binary may come from a `cargo test` build that links test-support, so
it is skipped rather than verdicted on.
"""

import os
import subprocess
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
FIXTURE = REPO_ROOT / "crates/reify-compiler/tests/fixtures/eval_annotation_smoke.ri"
TRUST_HOME = REPO_ROOT / "scripts/reify-bin-freshness.sh"
RELEASE_BIN = REPO_ROOT / "target/release/reify"

# reify-bin-freshness.sh `resolve` verdicts.
TRUSTED = 0
UNVOUCHED = 1
NOT_BUILT = 2


def _resolve_non_test_reify(test: unittest.TestCase) -> str:
    env_bin = os.environ.get("REIFY_BIN")
    if env_bin:
        return env_bin

    proc = subprocess.run(
        ["bash", str(TRUST_HOME), "resolve", str(REPO_ROOT)],
        capture_output=True,
        text=True,
        check=False,
    )
    line = proc.stdout.strip()
    if proc.returncode in (UNVOUCHED, NOT_BUILT):
        raise unittest.SkipTest(line)
    if proc.returncode != TRUSTED:
        test.fail(
            f"{TRUST_HOME} resolve exited {proc.returncode}\n"
            f"--- stdout ---\n{proc.stdout}\n--- stderr ---\n{proc.stderr}"
        )
    if Path(line) != RELEASE_BIN:
        raise unittest.SkipTest(
            f"trusted reify binary is {line}, not {RELEASE_BIN}: only the release "
            "pre-build (`cargo build --release -p reify-cli`) is known to be a "
            "non-test build; a debug binary may come from a `cargo test` build "
            "that links reify-compiler's test-support feature"
        )
    return line


class ReleaseBuildOmitsTestEval(unittest.TestCase):
    def test_release_reify_reports_test_eval_unknown(self) -> None:
        reify = _resolve_non_test_reify(self)
        proc = subprocess.run(
            [reify, "check", str(FIXTURE)],
            capture_output=True,
            text=True,
            check=False,
        )
        streams = f"--- stdout ---\n{proc.stdout}\n--- stderr ---\n{proc.stderr}"
        self.assertEqual(
            proc.returncode,
            0,
            f"`{reify} check` on {FIXTURE} exited {proc.returncode}; an unknown "
            f"annotation is only a warning\n{streams}",
        )
        self.assertIn(
            "unknown annotation @test_eval",
            proc.stdout + proc.stderr,
            f"`{reify}` is a non-test build, so the test-only @test_eval must be "
            f"reported as an unknown annotation\n{streams}",
        )


if __name__ == "__main__":
    unittest.main()
