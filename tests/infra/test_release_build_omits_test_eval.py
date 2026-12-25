#!/usr/bin/env python3
"""A shipped (non-test) `reify` build reports the test-only @test_eval unknown.

Every SCHEMAS entry in a non-test build names an annotation a user may write.
@test_eval exists only to drive the materialization-time evaluation path in
tests, so it is compiled in only under cfg(test) or reify-compiler's
test-support feature, and a shipped binary must treat it like any other
unregistered annotation: a warning, exit 0.

The opposite direction (the test build accepts it) is pinned by
crates/reify-cli/tests/harness_cli_check/cli_check_test_eval_annotation.rs on the same
fixture.

Two arms hold the rule that test-support reaches only test builds:

- Static, always run: with dev-dependencies left out, the workspace-wide
  feature resolution enables no `test-support` on reify-compiler. Every
  shipped binary is built that way (`reify`, reify-gui, ...), so a normal or
  build dependency that turns the feature on anywhere in the workspace, by
  itself or through a feature that forwards to it, reds here. The wrapper
  fetches the locked inputs first, so the resolve runs `--frozen`.
- Behavioural, on a binary: the release `reify` reports @test_eval unknown.
  A non-empty REIFY_BIN is the operator's handoff of a non-test build and is
  used verbatim. Otherwise scripts/reify-bin-freshness.sh decides, and only
  target/release/reify is used: the merge gate pre-builds it with
  `cargo build --release -p reify-cli`, which activates no dev-dependencies.
  A debug binary may come from a `cargo test` build that links test-support,
  so it is skipped rather than verdicted on.
"""

import os
import subprocess
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
FIXTURE = REPO_ROOT / "crates/reify-compiler/tests/fixtures/eval_annotation_smoke.ri"
TRUST_HOME = REPO_ROOT / "scripts/reify-bin-freshness.sh"
RELEASE_BIN = REPO_ROOT / "target/release/reify"

# The platform the wrapper's `cargo_inputs_fetch` fetched for: `--frozen` can
# resolve only what is already in the shared registry cache.
TARGET_TRIPLE = "x86_64-unknown-linux-gnu"
NON_TEST_RESOLUTION = [
    "cargo", "tree", "--workspace", "-e", "normal,build",
    "--target", TARGET_TRIPLE, "--frozen", "--prefix", "none", "-f", "{p}|{f}",
]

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
    def test_no_non_test_resolution_enables_test_support(self) -> None:
        proc = subprocess.run(
            NON_TEST_RESOLUTION,
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        command = " ".join(NON_TEST_RESOLUTION)
        self.assertEqual(
            proc.returncode,
            0,
            f"`{command}` exited {proc.returncode}\n--- stderr ---\n{proc.stderr}",
        )
        feature_sets = [
            line.split("|", 1)[1].removesuffix(" (*)").split(",")
            for line in proc.stdout.splitlines()
            if line.startswith("reify-compiler v") and "|" in line
        ]
        self.assertTrue(
            feature_sets,
            f"`{command}` printed no reify-compiler node\n--- stdout ---\n{proc.stdout}",
        )
        for features in feature_sets:
            self.assertNotIn(
                "test-support",
                features,
                "a normal or build dependency enables reify-compiler's test-support "
                "feature, so a shipped build would register @test_eval and the "
                "#[doc(hidden)] test shims; enable it only through "
                "[dev-dependencies]. Find the enabler with `cargo tree --workspace "
                f"-e features,normal,build -i reify-compiler --target {TARGET_TRIPLE}`",
            )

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
            f"`{reify}` is taken as a non-test build, so the test-only @test_eval "
            "must be reported as an unknown annotation. If target/release/reify came "
            "from a `cargo test --release` or `cargo nextest run --release` build, it "
            "links test-support and this red is not a defect: rebuild it with "
            f"`cargo build --release -p reify-cli`\n{streams}",
        )


if __name__ == "__main__":
    unittest.main()
