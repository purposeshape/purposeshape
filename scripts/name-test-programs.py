#!/usr/bin/env python3
"""name-test-programs — write a Rust test pass's programs and the workspace's programs it leaves out (task 12926).

usage: name-test-programs.py --programs P --left-out L --run-args F -- <cargo selection args>

The naming step of a test pass, the first of name, build, list and run. It
reads `cargo metadata --no-deps --locked --offline --format-version 1` from
the current directory, parses the selection (`--workspace` or `-p <pkg>`...,
`--release`, `--features f`) and writes, one nextest binary id per line,
sorted:

- P, the pass's programs: the files the build step reads its targets from;
- L, the workspace pass's programs P does not name: the programs the dep-info
  check is told this build did not build.

It also writes F, the words the pass's run adds to nextest's own, empty: only
the test-unit cache's `open` ever adds one (reify_verify.testunits), and a run
must not read the word an older one left in a warm lane.

The rule is reify_verify.programs'; this script only runs it. All three files are
removed first, so a failed naming leaves none for a later step to read.
cargo comes from PATH, as the gate's CARGO steps take it.

Exit status: 0 the files written; 2 a usage or input error (an unknown
selection word, a selection the rule refuses, metadata that does not decode);
otherwise cargo's own status when `cargo metadata` fails.
"""

import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from reify_verify import atomicfile, programs  # noqa: E402  (after sys.path manipulation)
from reify_verify.stepproc import shell_status  # noqa: E402  (after sys.path manipulation)

EXIT_USAGE = 2
METADATA = ("cargo", "metadata", "--no-deps", "--locked", "--offline", "--format-version", "1")


def parse_args(argv: list[str]) -> tuple[argparse.Namespace, list[str]]:
    own, separator, selection = programs.split_script_argv(argv)
    parser = argparse.ArgumentParser(
        prog="name-test-programs.py",
        usage="name-test-programs.py --programs P --left-out L --run-args F -- <cargo selection args>",
    )
    parser.add_argument("--programs", type=Path, required=True)
    parser.add_argument("--left-out", type=Path, required=True)
    parser.add_argument("--run-args", type=Path, required=True)
    args = parser.parse_args(own)
    if not separator:
        parser.error("the cargo selection follows `--`")
    return args, selection


def main(argv: list[str]) -> int:
    args, selection_words = parse_args(argv)
    for path in (args.programs, args.left_out, args.run_args):
        path.unlink(missing_ok=True)
    try:
        selection = programs.parse_cargo_args(selection_words)
    except ValueError as error:
        print(f"name-test-programs: {error}", file=sys.stderr)
        return EXIT_USAGE
    metadata = subprocess.run(METADATA, stdout=subprocess.PIPE, text=True)
    if metadata.returncode != 0:
        status = shell_status(metadata.returncode)
        print(f"name-test-programs: `{' '.join(METADATA)}` exited {status}", file=sys.stderr)
        return status
    try:
        decoded = json.loads(metadata.stdout)
        named = programs.pass_programs(decoded, selection)
        left_out = programs.left_out(decoded, named)
    except (ValueError, KeyError, TypeError) as error:
        print(f"name-test-programs: {error}", file=sys.stderr)
        return EXIT_USAGE
    programs.write_programs(args.programs, named)
    programs.write_programs(args.left_out, left_out)
    args.run_args.parent.mkdir(parents=True, exist_ok=True)
    atomicfile.write_text(args.run_args, "")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
