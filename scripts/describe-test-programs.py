#!/usr/bin/env python3
"""describe-test-programs — write a Rust test pass's A8.4 programs documents (task 12928).

usage: describe-test-programs.py begin --pass P --programs F --document D --config-file C
                                       [--heavy TERM] [--run-ignored] -- <cargo selection args>
       describe-test-programs.py open --begin B --binaries-metadata M --cargo-metadata C --tests T --document D

begin runs between a pass's naming and its build. It writes D, the begin
document: each program the naming wrote to F, named `<binary id>@<P>`, with
the pass's selection (the heavy term, --run-ignored and the filters of the
generated nextest config C) and facts (the cargo selection's and the
host's), and the pass's launch.

open runs between the listing and the run. It reads the begin document B, the
build's binaries metadata M and cargo metadata C, and the listing T, and
writes D, the open document: each program M built, with its repo-relative
path, the tests T lists for it, and, when cargo's records of this very build
can be read, its inputs (reify_verify.builtinputs). A harness unit's inputs
also carry harness_layout.DEP_INFO_CHECK_INPUTS.

dark-factory reads the documents (`$DF_VERIFY_UNITS begin/open`); this script
makes no call. Each subcommand removes D first. What a pass cannot state
(facts, selection, launch) and a missing or malformed input file mean no
document for the pass, with one line saying why: no document means every
program builds and runs. A program whose records cannot be read is sent
without inputs. The rules: docs/prds/v0_6/skip-unchanged-tests.md, "The
programs of a verify".

Exit status: 0 whenever a document is written or cannot be (one line on
stderr says which); 2 a usage error (an unknown option or selection word).
"""

import argparse
import json
import os
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import harness_layout  # noqa: E402  (after sys.path manipulation)
from canon_run import Refusal, read_stamp  # noqa: E402  (after sys.path manipulation)
from reify_verify import builtinputs, passfacts, programs  # noqa: E402  (after sys.path manipulation)
from reify_verify.programs import PassName, ProgramKind  # noqa: E402  (after sys.path manipulation)

PROG = "describe-test-programs"
EXIT_USAGE = 2
BEGIN_USAGE = (
    "describe-test-programs.py begin --pass P --programs F --document D --config-file C "
    "[--heavy TERM] [--run-ignored] -- <cargo selection args>"
)
OPEN_USAGE = (
    "describe-test-programs.py open --begin B --binaries-metadata M --cargo-metadata C --tests T --document D"
)


class NoDocument(Exception):
    """The pass gets no document; the message says why."""


def parse_args(argv: list[str]) -> tuple[argparse.Namespace, list[str] | None]:
    own, separator, selection = programs.split_script_argv(argv)
    parser = argparse.ArgumentParser(prog="describe-test-programs.py")
    commands = parser.add_subparsers(dest="command", required=True)
    begin = commands.add_parser("begin", usage=BEGIN_USAGE)
    begin.add_argument("--pass", dest="pass_name", required=True, choices=[name.value for name in PassName])
    begin.add_argument("--programs", type=Path, required=True)
    begin.add_argument("--document", type=Path, required=True)
    begin.add_argument("--config-file", type=Path, required=True)
    begin.add_argument("--heavy", default=None)
    begin.add_argument("--run-ignored", action="store_true")
    opened = commands.add_parser("open", usage=OPEN_USAGE)
    for option in ("--begin", "--binaries-metadata", "--cargo-metadata", "--tests", "--document"):
        opened.add_argument(option, type=Path, required=True)
    args = parser.parse_args(own)
    if args.command == "begin" and not separator:
        begin.error("the cargo selection follows `--`")
    if args.command == "open" and separator:
        opened.error("open takes no cargo selection")
    return args, selection


def main(argv: list[str]) -> int:
    args, selection_words = parse_args(argv)
    args.document.unlink(missing_ok=True)
    root = Path.cwd()
    try:
        if args.command == "begin":
            try:
                selection = programs.parse_cargo_args(selection_words)
            except ValueError as error:
                print(f"{PROG}: {error}", file=sys.stderr)
                return EXIT_USAGE
            document = begin_document(args, selection, root)
            programs.write_document(args.document, document)
            print(f"{PROG}: begin: wrote {args.document} ({len(document.programs)} programs)", file=sys.stderr)
        else:
            document, without = open_document(args, root)
            programs.write_document(args.document, document)
            with_inputs = sum(entry.built.inputs is not None for entry in document.programs)
            first = f", first {without[0][0]}: {without[0][1]}" if without else ""
            print(
                f"{PROG}: open: wrote {args.document} ({len(document.programs)} programs, {with_inputs} with inputs; "
                f"{len(without)} without{first})",
                file=sys.stderr,
            )
    except NoDocument as reason:
        what = f"the {args.pass_name}" if args.command == "begin" else "this"
        print(f"{PROG}: {args.command}: no document for {what} pass: {reason}", file=sys.stderr)
    return 0


def stated(result):
    if isinstance(result, passfacts.Unstated):
        raise NoDocument(result.reason)
    return result.value


def begin_document(args: argparse.Namespace, selection: programs.Selection, root: Path) -> programs.ProgramsDocument:
    try:
        named = programs.read_programs(args.programs)
    except (OSError, ValueError) as error:
        raise NoDocument(f"programs file {args.programs}: {error}") from None
    filters = stated(passfacts.config_filters_of(args.config_file))
    facts = {**programs.selection_facts(selection), **stated(passfacts.pass_facts(root, os.environ))}
    launch = stated(passfacts.pass_launch(root, os.environ, args.config_file))
    selection_hash = programs.selection_hash(args.heavy, args.run_ignored, filters)
    pass_name = PassName(args.pass_name)
    return programs.ProgramsDocument(
        launch=launch,
        programs=tuple(programs.ProgramEntry(program, pass_name, selection_hash, facts) for program in named),
    )


def read_json(path: Path, what: str) -> object:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise NoDocument(f"{what} {path}: {error}") from None


def open_document(args: argparse.Namespace, root: Path) -> tuple[programs.ProgramsDocument, list[tuple[str, str]]]:
    try:
        begun = programs.ProgramsDocument.from_json(read_json(args.begin, "begin document"))
    except ValueError as error:
        raise NoDocument(f"begin document {args.begin}: {error}") from None
    binaries = read_json(args.binaries_metadata, "binaries metadata")
    metadata = read_json(args.cargo_metadata, "cargo metadata")
    listing = read_json(args.tests, "listing")
    try:
        return describe_built(begun, binaries, metadata, listing, root)
    except (KeyError, TypeError, ValueError) as error:
        raise NoDocument(f"malformed build records ({type(error).__name__}: {error})") from None


def describe_built(begun, binaries, metadata, listing, root):
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR") or root / "target")
    if not target_dir.is_absolute():
        target_dir = root / target_dir
    try:
        built_at = read_stamp(target_dir)
    except Refusal as error:
        raise NoDocument(str(error)) from None
    spellings = (built_at, str(root)) if built_at else (str(root),)
    checkout = builtinputs.Checkout(root=root, spellings=spellings, target_dir=target_dir)

    def real(path: str) -> Path:
        for spelling in spellings:
            if path == spelling or path.startswith(spelling.rstrip("/") + "/"):
                return root / os.path.relpath(path, spelling)
        return Path(path)

    recorded_target = real(binaries["rust-build-meta"]["target-directory"])
    if os.path.normpath(recorded_target) != os.path.normpath(target_dir):
        raise NoDocument(f"the build's target dir {recorded_target} is not this step's {target_dir}")
    packages, test_sources = workspace(metadata)
    built = {entry["binary-id"]: entry for entry in binaries["rust-binaries"].values()}
    suites = listing["rust-suites"]
    indexes: dict[Path, builtinputs.FingerprintIndex] = {}
    entries, without = [], []
    for entry in begun.programs:
        binary = built.get(entry.program.binary_id)
        if binary is None:
            continue
        path = real(binary["binary-path"])
        if not path.is_relative_to(root):
            raise NoDocument(f"{entry.name}: binary {path} is outside the checkout {root}")
        rel = path.relative_to(root).as_posix()
        suite = suites.get(entry.program.binary_id)
        if suite is None:
            tests, inputs = (), None
            without.append((entry.name, "the listing does not list it"))
        else:
            tests = tuple(
                name for name, case in suite["testcases"].items() if case["filter-match"]["status"] == "matches"
            )
            profile = path.parent.parent
            if profile not in indexes:
                indexes[profile] = builtinputs.FingerprintIndex.read(profile)
            extra = ()
            if entry.program.kind is ProgramKind.TEST and is_harness(entry.program, packages, test_sources):
                extra = harness_layout.DEP_INFO_CHECK_INPUTS
            found = builtinputs.program_inputs(
                rel, checkout, packages, indexes[profile], programs.FIXED_BUILD_INPUTS,
                programs.FIXED_BUILD_INPUT_DIRS, os.environ, extra_inputs=extra,
            )
            inputs = None
            if isinstance(found, builtinputs.NoInputs):
                without.append((entry.name, found.reason))
            else:
                inputs = found
        entries.append(programs.ProgramEntry(
            entry.program, entry.pass_name, entry.selection, entry.facts,
            programs.Built(path=rel, tests=tests, inputs=inputs),
        ))
    return programs.ProgramsDocument(launch=begun.launch, programs=tuple(entries)), without


def workspace(metadata) -> tuple[dict[str, str], dict[tuple[str, str], str]]:
    """Each workspace member's dir, and each of its test targets' source, both relative to the workspace root."""
    workspace_root = metadata["workspace_root"]
    members = set(metadata["workspace_members"])
    packages, test_sources = {}, {}
    for package in metadata["packages"]:
        if package["id"] not in members:
            continue
        directory = os.path.relpath(os.path.dirname(package["manifest_path"]), workspace_root)
        packages[package["name"]] = Path(directory).as_posix()
        for target in package["targets"]:
            if "test" in target["kind"]:
                test_sources[(package["name"], target["name"])] = Path(
                    os.path.relpath(target["src_path"], workspace_root)
                ).as_posix()
    return packages, test_sources


def is_harness(program: programs.Program, packages, test_sources) -> bool:
    source = test_sources.get((program.package, program.target))
    return source is not None and harness_layout.is_harness_unit(packages[program.package], source)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
