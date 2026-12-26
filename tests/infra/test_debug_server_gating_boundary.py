#!/usr/bin/env python3
"""Drift guard for reify-gui's debug_server / debug_protocol gating boundary.

Asserts clauses C1-C4 of docs/prds/debug-server-gating-boundary.md §5, as §8 β
lays out. The full shape of the gui-feature test pass is guarded by
tests/infra/test_verify_gui_feature_test_pass.sh, (b8) included; this member
checks only that the emitted pass carries no filterset. The discovered gate
member is the sibling test_debug_server_gating_boundary.sh.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Iterator
from dataclasses import dataclass
from enum import Enum
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
INFRA_DIR = Path(__file__).resolve().parent

sys.path.insert(0, str(INFRA_DIR))

import source_count_ratchet as scr  # noqa: E402

GUI_SRC = "gui/src-tauri/src"
LIB = f"{GUI_SRC}/lib.rs"
TESTS_MOD = f"{GUI_SRC}/tests/mod.rs"
PROTOCOL = f"{GUI_SRC}/debug_protocol.rs"
PROTOCOL_TESTS = f"{GUI_SRC}/tests/debug_protocol_tests.rs"
SERVER = f"{GUI_SRC}/debug_server.rs"
ANCHORS = ("tool_defs", "mcp_content_blocks", "parse_debug_port")

GUI_FEATURE = r'feature\s*=\s*"gui"'
GUI_GATE = r'\bcfg\s*\(\s*feature\s*=\s*"gui"\s*\)'
INNER_ATTRIBUTE = re.compile(r"#!\[[^\]]*\]")
ITEM_ENDS = ";{}"


class Clause(Enum):
    C1 = "C1 placement: debug_protocol is the ungated home of the non-Tauri half"
    C2 = "C2 residue: debug_server stays gui-gated and test-free"
    C3 = "C3 purity: debug_protocol and its tests have no gui contact"
    C4 = "C4 no filter: the gui-feature test pass carries no filterset"


@dataclass(frozen=True)
class Violation:
    clause: Clause
    site: scr.Site
    what: str

    def __str__(self) -> str:
        return f"{self.clause.value}: {self.site}: {self.what}"


@dataclass(frozen=True)
class Declaration:
    """`mod MODULE;` in FILE, whose attribute stack must (gated) or must not carry the gui cfg;
    an ungated one must not inherit it from FILE's inner attributes either."""

    clause: Clause
    file: str
    module: str
    gated: bool
    remedy: str


@dataclass(frozen=True)
class Forbidden:
    """`strings`: the pattern also reads string-literal bodies, as a cfg's `"gui"` needs."""

    pattern: str
    remedy: str
    strings: bool = False


RUST_TOKEN = re.compile(
    r"(?P<comment>//[^\n]*|/\*.*?\*/)"
    r'|(?<!\w)b?r(?P<hashes>#*)"(?P<raw>.*?)"(?P=hashes)'
    r'|"(?P<body>(?:\\.|[^"\\])*)"'
    r"|'(?:\\(?:u\{[0-9A-Fa-f]*\}|.)|[^\\'\n])'",
    re.DOTALL)


def blank(text: str) -> str:
    return re.sub(r"[^\n]", " ", text)


def scrub(raw: str, strings: bool) -> str:
    """RAW with comments blanked and, unless STRINGS, string-literal bodies blanked too.
    Length and line breaks are kept, so offsets and line numbers carry over."""
    def replace(token: re.Match) -> str:
        if token["comment"] is not None:
            return blank(token[0])
        body = next((group for group in ("raw", "body") if token[group] is not None), None)
        if strings or body is None:
            return token[0]
        start, end = (offset - token.start() for offset in token.span(body))
        return token[0][:start] + blank(token[body]) + token[0][end:]
    return RUST_TOKEN.sub(replace, raw)


@dataclass(frozen=True)
class RustSource:
    """`code` keeps string-literal bodies and `blanked` turns them to spaces; an offset in one
    is the same offset in the other."""

    code: str
    blanked: str

    @classmethod
    def read(cls, path: Path) -> RustSource:
        raw = path.read_text(encoding="utf-8", errors="replace")
        return cls(scrub(raw, strings=True), scrub(raw, strings=False))


PROTOCOL_DECL = Declaration(
    Clause.C1, LIB, "debug_protocol", gated=False,
    remedy="declare `pub mod debug_protocol;` with no gui cfg: every build compiles the "
           "non-Tauri half")
TESTS_DECL = Declaration(
    Clause.C1, LIB, "tests", gated=False,
    remedy="declare `#[cfg(test)] mod tests;` with no gui cfg: it holds debug_protocol_tests, so "
           "a gui cfg here moves every debug_protocol test out of the default pass")
PROTOCOL_TESTS_DECL = Declaration(
    Clause.C1, TESTS_MOD, "debug_protocol_tests", gated=False,
    remedy="declare `mod debug_protocol_tests;` with no gui cfg, or the moved tests leave the "
           "default pass")
UNGATED_CHAIN = (PROTOCOL_DECL, TESTS_DECL, PROTOCOL_TESTS_DECL)
SERVER_DECL = Declaration(
    Clause.C2, LIB, "debug_server", gated=True,
    remedy='keep `#[cfg(feature = "gui")]` on `pub mod debug_server;`: it is the axum + '
           "DebugBridge half")

SERVER_FORBIDDEN = (
    Forbidden(r"#\[\s*(?:\w+\s*::\s*)*test\b",
              "a test that needs DebugServerState goes in the gated "
              "src/tests/debug_server_tests.rs, never back inline; any other test goes in "
              "src/tests/debug_protocol_tests.rs"),
    Forbidden(r"#\[\s*cfg\s*\(\s*test\s*\)\s*\](?:\s*#\[[^\]]*\])*\s*"
              r"(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+",
              "debug_server holds no test module; move its tests to the gated "
              "src/tests/debug_server_tests.rs"),
)
PROTOCOL_FORBIDDEN = (
    Forbidden(GUI_FEATURE, "debug_protocol and its tests compile in every build; drop the "
                           "gui cfg, or move the item to debug_server", strings=True),
    Forbidden(r"\btauri", "tauri contact belongs in the gui-gated debug_server"),
    Forbidden(r"\bDebugBridge\b", "DebugBridge belongs in the gui-gated debug_server"),
    Forbidden(r"\bDebugServerState\b", "DebugServerState belongs in the gui-gated "
                                       "debug_server and its tests in "
                                       "src/tests/debug_server_tests.rs"),
    Forbidden(r"\baxum\s*::\s*(?:\{[^;]*?)?\brouting\b",
              "the axum router belongs in the gui-gated debug_server"),
)


def module_files(root: Path, rel: str) -> tuple[Path, ...]:
    path = root / rel
    nested = scr.moddir(path)
    return ((path,) if path.is_file() else ()) + (
        tuple(sorted(nested.rglob("*.rs"))) if nested.is_dir() else ())


def matches(text: str, pattern: str) -> Iterator[tuple[int, str]]:
    for match in re.finditer(pattern, text, re.MULTILINE):
        yield text.count("\n", 0, match.start()) + 1, " ".join(match.group(0).split())


def forbidden_hits(root: Path, clause: Clause, rel: str,
                   rules: tuple[Forbidden, ...]) -> tuple[Violation, ...]:
    hits = []
    for path in module_files(root, rel):
        source = RustSource.read(path)
        for rule in rules:
            text = source.code if rule.strings else source.blanked
            hits += [Violation(clause, scr.Site(scr.relative(root, path), line),
                               f"`{token}`: {rule.remedy}")
                     for line, token in matches(text, rule.pattern)]
    return tuple(hits)


def absent(root: Path, clause: Clause, *rels: str) -> tuple[Violation, ...]:
    return tuple(Violation(clause, scr.Site(rel, 0),
                           "file is missing; the gating contract names this path, so a move "
                           "or rename updates this guard in the same diff")
                 for rel in rels if not (root / rel).is_file())


def declaration_stack(source: RustSource, module: str) -> tuple[int, str] | None:
    """The line of `mod MODULE;` and its outer attributes: all code since the previous item ended,
    so a multi-line attribute counts in full."""
    offset = 0
    for number, line in enumerate(source.blanked.split("\n"), start=1):
        declared = scr.MOD_DECL.match(line)
        if declared and declared["name"] == module:
            start = max(source.blanked.rfind(end, 0, offset) for end in ITEM_ENDS) + 1
            return number, INNER_ATTRIBUTE.sub("", source.code[start:offset + declared.end()])
        offset += len(line) + 1
    return None


def inner_gui_attributes(source: RustSource) -> Iterator[tuple[int, str]]:
    for attribute in INNER_ATTRIBUTE.finditer(source.blanked):
        text = source.code[attribute.start():attribute.end()]
        if re.search(GUI_FEATURE, text):
            yield source.code.count("\n", 0, attribute.start()) + 1, " ".join(text.split())


def declaration_violations(root: Path, decl: Declaration) -> tuple[Violation, ...]:
    if not (root / decl.file).is_file():
        return absent(root, decl.clause, decl.file)
    source = RustSource.read(root / decl.file)
    found = declaration_stack(source, decl.module)
    if found is None:
        return (Violation(decl.clause, scr.Site(decl.file, 0),
                          f"declares no `mod {decl.module};`: {decl.remedy}"),)
    line, stack = found
    declared_at = Violation(decl.clause, scr.Site(decl.file, line), decl.remedy)
    if decl.gated:
        return () if re.search(GUI_GATE, stack) else (declared_at,)
    inherited = tuple(Violation(decl.clause, scr.Site(decl.file, number),
                                f"`{attribute}` gates every module {decl.file} declares, "
                                f"`{decl.module}` included: {decl.remedy}")
                      for number, attribute in inner_gui_attributes(source))
    return ((declared_at,) if re.search(GUI_FEATURE, stack) else ()) + inherited


def definitions(root: Path, rel: str, name: str) -> tuple[scr.Site, ...]:
    return tuple(scr.Site(scr.relative(root, path), line)
                 for path in module_files(root, rel)
                 for line, _ in matches(RustSource.read(path).blanked, rf"\bfn\s+{name}\b"))


def anchor_violations(root: Path) -> tuple[Violation, ...]:
    found = []
    for name in ANCHORS:
        if not definitions(root, PROTOCOL, name):
            found.append(Violation(Clause.C1, scr.Site(PROTOCOL, 0),
                                   f"defines no `fn {name}`; the anti-regrowth anchors live in "
                                   "debug_protocol"))
        found += [Violation(Clause.C1, site,
                            f"`fn {name}` is defined in debug_protocol; import it, never "
                            "redefine it in debug_server")
                  for site in definitions(root, SERVER, name)]
    return tuple(found)


def c1_placement(root: Path) -> tuple[Violation, ...]:
    return (*absent(root, Clause.C1, PROTOCOL, PROTOCOL_TESTS),
            *(violation for decl in UNGATED_CHAIN for violation in declaration_violations(root, decl)),
            *anchor_violations(root))


def c2_residue(root: Path) -> tuple[Violation, ...]:
    return (*absent(root, Clause.C2, SERVER),
            *declaration_violations(root, SERVER_DECL),
            *forbidden_hits(root, Clause.C2, SERVER, SERVER_FORBIDDEN))


def c3_purity(root: Path) -> tuple[Violation, ...]:
    return (*forbidden_hits(root, Clause.C3, PROTOCOL, PROTOCOL_FORBIDDEN),
            *forbidden_hits(root, Clause.C3, PROTOCOL_TESTS, PROTOCOL_FORBIDDEN))


def tree_violations(root: Path) -> tuple[Violation, ...]:
    return (*c1_placement(root), *c2_residue(root), *c3_purity(root))


# Since task 12926 a pass's build names what it builds (scripts/build-test-programs.py
# -- -p reify-gui --features gui), and its listing and run read that build's files under
# target/reify-verify/debug+gui/, filtering by the pass's own package term alone.
BUILD_SCRIPT = "scripts/build-test-programs.py"
GUI_PASS_FILES = "target/reify-verify/debug+gui/"
TEST_VERB = r"cargo nextest (run|list)"
OWN_PACKAGE_FILTER = "-E 'package(reify-gui)'"
FILTER_FLAG = r"(?:^|\s)(?:-E|--filterset|--filter-expr)(?:\s|=|$)"


def _plan_lines(plan_text: str) -> tuple[tuple[int, str], ...]:
    return tuple((number, line) for number, line in enumerate(plan_text.split("\n"), start=1)
                 if not re.match(r"\s*#", line))


def gui_feature_build_lines(plan_text: str) -> tuple[tuple[int, str], ...]:
    return tuple((number, line) for number, line in _plan_lines(plan_text)
                 if BUILD_SCRIPT in line and "-p reify-gui" in line and "--features gui" in line)


def gui_feature_pass_lines(plan_text: str) -> tuple[tuple[int, str], ...]:
    """The gui-feature pass's listing and run: the nextest calls reading its build's files."""
    return tuple((number, line) for number, line in _plan_lines(plan_text)
                 if re.search(TEST_VERB, line) and GUI_PASS_FILES in line)


VERIFY_SH = REPO_ROOT / "scripts" / "verify.sh"
PLAN_ARGS = ("test", "--profile", "both", "--scope", "all", "--print-plan")
MERGE_PLAN_SOURCE = f"scripts/verify.sh {' '.join(PLAN_ARGS)} (merge role)"
STUB_CARGO = '#!/bin/sh\necho "cargo-nextest 0.0.0-stub"\nexit 0\n'


def emitted_merge_test_plan(root: Path) -> str:
    """The merge gate's test plan, with a stub `cargo` answering the planner's only cargo
    call (the `cargo nextest --version` probe), so no cargo runs."""
    with tempfile.TemporaryDirectory() as stubdir:
        stub = Path(stubdir) / "cargo"
        stub.write_text(STUB_CARGO, encoding="utf-8")
        stub.chmod(0o755)
        env = {**os.environ, "PATH": stubdir + os.pathsep + os.environ.get("PATH", ""),
               "DF_VERIFY_ROLE": "merge"}
        run = subprocess.run(
            ["bash", str(VERIFY_SH), *PLAN_ARGS],
            cwd=root, env=env, capture_output=True, text=True,
        )
    if run.returncode != 0:
        raise AssertionError(
            f"{Clause.C4.value}: {VERIFY_SH} {' '.join(PLAN_ARGS)} exited {run.returncode} "
            "with DF_VERIFY_ROLE=merge (cargo was stubbed to answer only the nextest probe); "
            f"stderr tail:\n{run.stderr[-2000:]}")
    return run.stdout


def c4_no_filter(plan_text: str, source: str) -> tuple[Violation, ...]:
    """The gui-feature pass's listing and run filter by nothing but the pass's own package term,
    which selects every test its build built."""
    passes = gui_feature_pass_lines(plan_text)
    if not passes or not gui_feature_build_lines(plan_text):
        return (Violation(Clause.C4, scr.Site(source, 0),
                          f"no gui-feature test pass (a {BUILD_SCRIPT} build with -p reify-gui and "
                          f"--features gui, and `cargo nextest run`/`list` over {GUI_PASS_FILES}) was "
                          "emitted, so C4 cannot hold; see tests/infra/test_verify_gui_feature_test_pass.sh (b1)"),)
    return tuple(Violation(Clause.C4, scr.Site(source, number),
                           f"`{line.strip()}`: drop the filter; the boundary narrows the gated "
                           "set, never the pass")
                 for number, line in passes
                 if re.search(FILTER_FLAG, line.replace(OWN_PACKAGE_FILTER, "", 1)))


TOOL_DEFS_FN = """\
/// The tool table the DebugBridge in debug_server dispatches over.
pub fn tool_defs() -> Vec<String> {
    Vec::new() // no tauri, no DebugServerState, no axum::routing here
}
"""

CONFORMING = {
    LIB: """\
pub mod debug;
pub mod debug_protocol;
#[cfg(feature = "gui")]
pub mod debug_server;

#[cfg(test)]
mod tests;
""",
    TESTS_MOD: """\
mod debug_protocol_tests;
""",
    PROTOCOL: """\
//! The non-Tauri half: no DebugServerState, DebugBridge, tauri or axum::routing.
//! Never #[cfg(feature = "gui")]; tauri::AppHandle stays in debug_server.

""" + TOOL_DEFS_FN + """
/// Wraps text the way DebugBridge replies; axum::routing::post serves it.
pub fn mcp_content_blocks(text: &str) -> Vec<String> {
    vec![text.to_string()] // DebugServerState never reaches this
}

pub fn parse_debug_port(raw: &str) -> Option<u16> {
    raw.parse().ok() // tauri-free
}
""",
    PROTOCOL_TESTS: """\
use crate::debug_protocol::parse_debug_port;

#[test]
fn parses_a_port() {
    assert_eq!(parse_debug_port("3939"), Some(3939));
}
""",
    SERVER: """\
use crate::debug_protocol::{tool_defs, mcp_content_blocks, parse_debug_port};

pub fn tool_count() -> usize {
    tool_defs().len()
}
""",
}


def write(root: Path, rel: str, text: str) -> None:
    path = root / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def conforming_tree(root: Path) -> None:
    for rel, text in CONFORMING.items():
        write(root, rel, text)


def edit(root: Path, rel: str, old: str, new: str) -> None:
    text = (root / rel).read_text(encoding="utf-8")
    if text.count(old) != 1:
        raise AssertionError(f"fixture edit: {old!r} is not unique in {rel}")
    write(root, rel, text.replace(old, new))


def append(root: Path, rel: str, text: str) -> None:
    write(root, rel, (root / rel).read_text(encoding="utf-8") + text)


def delete(root: Path, rel: str) -> None:
    (root / rel).unlink()


GUI_CFG = '#[cfg(feature = "gui")]\n'
MULTI_LINE_GUI_CFG = '#[cfg(\n    feature = "gui"\n)]\n'
LATER_STRING = 'pub const LATER: &str = "a quote a mis-read literal would close on";\n'

SEEDED_TREE_VIOLATIONS = (
    (Clause.C1, "debug_protocol.rs deleted", (PROTOCOL,),
     lambda root: delete(root, PROTOCOL)),
    (Clause.C1, "debug_protocol_tests.rs deleted", (PROTOCOL_TESTS,),
     lambda root: delete(root, PROTOCOL_TESTS)),
    (Clause.C1, "debug_protocol gated in lib.rs", (LIB,),
     lambda root: edit(root, LIB, "pub mod debug_protocol;\n",
                       GUI_CFG + "pub mod debug_protocol;\n")),
    (Clause.C1, "debug_protocol undeclared in lib.rs", (LIB,),
     lambda root: edit(root, LIB, "pub mod debug_protocol;\n", "")),
    (Clause.C1, "debug_protocol_tests gated in tests/mod.rs", (TESTS_MOD,),
     lambda root: edit(root, TESTS_MOD, "mod debug_protocol_tests;\n",
                       GUI_CFG + "mod debug_protocol_tests;\n")),
    (Clause.C1, "multi-line gui cfg above debug_protocol in lib.rs", (LIB,),
     lambda root: edit(root, LIB, "pub mod debug_protocol;\n",
                       MULTI_LINE_GUI_CFG + "pub mod debug_protocol;\n")),
    (Clause.C1, "the tests module gated in lib.rs", (LIB,),
     lambda root: edit(root, LIB, "#[cfg(test)]\nmod tests;\n",
                       '#[cfg(all(test, feature = "gui"))]\nmod tests;\n')),
    (Clause.C1, "inner gui cfg in tests/mod.rs", (TESTS_MOD,),
     lambda root: write(root, TESTS_MOD, '#![cfg(feature = "gui")]\n' + CONFORMING[TESTS_MOD])),
    (Clause.C1, "tool_defs moved into debug_server.rs", (PROTOCOL, SERVER),
     lambda root: (edit(root, PROTOCOL, TOOL_DEFS_FN, ""),
                   append(root, SERVER, TOOL_DEFS_FN))),
    (Clause.C1, "parse_debug_port duplicated into debug_server.rs", (SERVER,),
     lambda root: append(root, SERVER, "fn parse_debug_port(_: &str) -> Option<u16> { None }\n")),
    (Clause.C2, "#[test] in debug_server.rs", (SERVER,),
     lambda root: append(root, SERVER, "#[test] fn seeded() {}\n")),
    (Clause.C2, "#[tokio::test] in debug_server.rs", (SERVER,),
     lambda root: append(root, SERVER, "#[tokio::test] async fn seeded() {}\n")),
    (Clause.C2, "#[cfg(test)] mod tests in debug_server.rs", (SERVER,),
     lambda root: append(root, SERVER, "#[cfg(test)]\nmod tests {}\n")),
    (Clause.C2, "#[test] in a debug_server submodule file", (f"{GUI_SRC}/debug_server/extra.rs",),
     lambda root: write(root, f"{GUI_SRC}/debug_server/extra.rs", "#[test] fn seeded() {}\n")),
    (Clause.C2, "debug_server ungated in lib.rs", (LIB,),
     lambda root: edit(root, LIB, GUI_CFG + "pub mod debug_server;\n", "pub mod debug_server;\n")),
    (Clause.C2, "debug_server.rs deleted", (SERVER,),
     lambda root: delete(root, SERVER)),
    (Clause.C3, "use tauri in debug_protocol.rs", (PROTOCOL,),
     lambda root: append(root, PROTOCOL, "use tauri::AppHandle;\n")),
    (Clause.C3, "#![cfg(feature = \"gui\")] in debug_protocol_tests.rs", (PROTOCOL_TESTS,),
     lambda root: write(root, PROTOCOL_TESTS,
                        '#![cfg(feature = "gui")]\n' + CONFORMING[PROTOCOL_TESTS])),
    (Clause.C3, "gui cfg_attr in debug_protocol.rs", (PROTOCOL,),
     lambda root: edit(root, PROTOCOL, "pub fn parse_debug_port",
                       '#[cfg_attr(not(feature = "gui"), allow(dead_code))]\n'
                       "pub fn parse_debug_port")),
    (Clause.C3, "grouped axum routing import in debug_protocol.rs", (PROTOCOL,),
     lambda root: append(root, PROTOCOL, "use axum::{Router, routing::get};\n")),
    (Clause.C3, "DebugServerState in a debug_protocol_tests submodule file",
     (f"{GUI_SRC}/tests/debug_protocol_tests/sub.rs",),
     lambda root: write(root, f"{GUI_SRC}/tests/debug_protocol_tests/sub.rs",
                        "fn seeded(_: &crate::debug_server::DebugServerState) {}\n")),
    (Clause.C3, "DebugBridge in debug_protocol.rs", (PROTOCOL,),
     lambda root: append(root, PROTOCOL, "pub struct Seeded(pub DebugBridge);\n")),
    (Clause.C3, "tauri after a string literal holding //", (PROTOCOL,),
     lambda root: append(root, PROTOCOL, 'pub const URL: &str = "http://127.0.0.1"; '
                                         "pub type Seeded = tauri::AppHandle;\n" + LATER_STRING)),
    (Clause.C3, "tauri after a '\"' char literal", (PROTOCOL,),
     lambda root: append(root, PROTOCOL, "pub const QUOTE: char = '\"'; "
                                         "pub type Seeded = tauri::AppHandle;\n" + LATER_STRING)),
    (Clause.C3, "tauri after a raw string ending in a backslash", (PROTOCOL,),
     lambda root: append(root, PROTOCOL, 'pub const RAW: &str = r"C:\\"; '
                                         "pub type Seeded = tauri::AppHandle;\n" + LATER_STRING)),
)

CONFORMING_EDITS = (
    ("gui words inside a debug_protocol.rs string literal",
     lambda root: append(root, PROTOCOL, 'pub const SEEDED: &str = "reload the tauri window; '
                                         'DebugServerState and DebugBridge stay behind '
                                         'axum::routing";\n')),
    ("gui words inside a debug_protocol_tests.rs raw string",
     lambda root: append(root, PROTOCOL_TESTS, 'const SEEDED: &str = r#"use tauri::AppHandle; '
                                               '"DebugServerState""#;\n')),
    ("a multi-line gui cfg on debug_server in lib.rs",
     lambda root: edit(root, LIB, GUI_CFG + "pub mod debug_server;\n",
                       MULTI_LINE_GUI_CFG + "pub mod debug_server;\n")),
    ("a non-gui inner attribute in lib.rs and tests/mod.rs",
     lambda root: (write(root, LIB, "#![allow(clippy::mutable_key_type)]\n" + CONFORMING[LIB]),
                   write(root, TESTS_MOD, "#![allow(dead_code)]\n" + CONFORMING[TESTS_MOD]))),
)


class TreeClauseSensitivity(unittest.TestCase):
    """C1-C3 flag every seeded violation and clear the conforming tree."""

    def tree(self, mutate=None) -> Path:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        root = Path(scratch.name)
        conforming_tree(root)
        if mutate:
            mutate(root)
        return root

    def test_conforming_tree_clears(self):
        self.assertEqual(tree_violations(self.tree()), ())

    def test_each_conforming_edit_clears(self):
        for label, mutate in CONFORMING_EDITS:
            with self.subTest(conforming=label):
                self.assertEqual(tree_violations(self.tree(mutate)), ())

    def test_each_seeded_violation_is_flagged_at_its_file(self):
        for clause, label, paths, mutate in SEEDED_TREE_VIOLATIONS:
            with self.subTest(clause=clause.name, seeded=label):
                found = {(v.clause, v.site.path) for v in tree_violations(self.tree(mutate))}
                for path in paths:
                    self.assertIn((clause, path), found)

    def test_a_violation_prints_clause_path_and_line(self):
        root = self.tree(lambda root: append(root, SERVER, "#[test] fn seeded() {}\n"))
        printed = [str(v) for v in tree_violations(root) if v.clause is Clause.C2]
        self.assertTrue(printed, "the seeded #[test] produced no C2 violation")
        self.assertIn("C2", printed[0])
        self.assertRegex(printed[0], re.escape(SERVER) + r":[1-9][0-9]*: ")


GUI_BUILD_LINE = (
    "if test -f gui/src-tauri/Cargo.toml; then ./scripts/ensure-gui-sidecar-placeholder.sh"
    " && timeout --kill-after=60 45m nice -n 5 python3 -I -B scripts/build-test-programs.py"
    " --programs target/reify-verify/debug+gui/programs.txt"
    " --binaries-metadata target/reify-verify/debug+gui/binaries.json"
    " --cargo-metadata target/reify-verify/debug+gui/cargo-metadata.json"
    " -- -p reify-gui --features gui --config-file /tmp/reify-nextest-occt.<print-plan-placeholder>; fi 9<&-")
GUI_PASS_LINE = (
    "if test -f gui/src-tauri/Cargo.toml; then ./scripts/ensure-gui-sidecar-placeholder.sh"
    " && timeout --kill-after=60 45m nice -n 5 cargo nextest run"
    " --binaries-metadata target/reify-verify/debug+gui/binaries.json"
    " --cargo-metadata target/reify-verify/debug+gui/cargo-metadata.json -E 'package(reify-gui)'"
    " --config-file /tmp/reify-nextest-occt.<print-plan-placeholder>; fi 9<&-")
OTHER_PLAN_LINES = (
    "# a comment line that names the -E flag is not a pass",
    "cargo nextest run --workspace --config-file x -E 'not test(heavy)'",
    "cargo clippy -p reify-gui --features gui --all-targets -- -D warnings",
)
PLAN_SOURCE = "fixture plan"


def plan(*gui_lines: str) -> str:
    build = (GUI_BUILD_LINE,) if gui_lines else ()
    return "\n".join((*OTHER_PLAN_LINES, *build, *gui_lines)) + "\n"


def filtered_gui_line(flag: str) -> str:
    return GUI_PASS_LINE.replace("; fi", f" {flag}; fi")


SEEDED_PLANS = (
    ("-E filterset on the gui pass", plan(filtered_gui_line("-E 'test(foo)'"))),
    ("--filterset on the gui pass", plan(filtered_gui_line("--filterset 'test(foo)'"))),
    ("--filter-expr= on the gui pass", plan(filtered_gui_line("--filter-expr=test(foo)"))),
    ("no gui-feature test pass emitted", plan()),
)


class PlanClauseSensitivity(unittest.TestCase):
    """C4 flags a filtered or missing gui-feature test pass and clears the emitted shape."""

    def test_conforming_plan_clears(self):
        self.assertEqual(c4_no_filter(plan(GUI_PASS_LINE), PLAN_SOURCE), ())

    def test_each_seeded_plan_is_flagged(self):
        for label, text in SEEDED_PLANS:
            with self.subTest(seeded=label):
                violations = c4_no_filter(text, PLAN_SOURCE)
                self.assertTrue(violations, f"{label}: no C4 violation")
                self.assertEqual({(v.clause, v.site.path) for v in violations},
                                 {(Clause.C4, PLAN_SOURCE)})


class LiveTree(unittest.TestCase):
    """The real checkout honours every clause; a failure lists each violation verbatim."""

    def assert_none(self, violations: tuple[Violation, ...]) -> None:
        if violations:
            self.fail("\n".join(map(str, violations)))

    def test_c1_placement(self):
        self.assert_none(c1_placement(REPO_ROOT))

    def test_c2_residue(self):
        self.assert_none(c2_residue(REPO_ROOT))

    def test_c3_purity(self):
        self.assert_none(c3_purity(REPO_ROOT))

    def test_c4_no_filter(self):
        self.assert_none(c4_no_filter(emitted_merge_test_plan(REPO_ROOT), MERGE_PLAN_SOURCE))


if __name__ == "__main__":
    unittest.main()
