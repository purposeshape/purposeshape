#!/usr/bin/env python3
"""Drift guard for reify-gui's debug_server / debug_protocol gating boundary."""

from __future__ import annotations

import re
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
INFRA_DIR = Path(__file__).resolve().parent

sys.path.insert(0, str(INFRA_DIR))

import source_count_ratchet as scr  # noqa: E402,F401

GUI_SRC = "gui/src-tauri/src"
LIB = f"{GUI_SRC}/lib.rs"
TESTS_MOD = f"{GUI_SRC}/tests/mod.rs"
PROTOCOL = f"{GUI_SRC}/debug_protocol.rs"
PROTOCOL_TESTS = f"{GUI_SRC}/tests/debug_protocol_tests.rs"
SERVER = f"{GUI_SRC}/debug_server.rs"
ANCHORS = ("tool_defs", "mcp_content_blocks", "parse_debug_port")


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

SEEDED_TREE_VIOLATIONS = (
    ("C1", "debug_protocol.rs deleted", (PROTOCOL,),
     lambda root: delete(root, PROTOCOL)),
    ("C1", "debug_protocol_tests.rs deleted", (PROTOCOL_TESTS,),
     lambda root: delete(root, PROTOCOL_TESTS)),
    ("C1", "debug_protocol gated in lib.rs", (LIB,),
     lambda root: edit(root, LIB, "pub mod debug_protocol;\n",
                       GUI_CFG + "pub mod debug_protocol;\n")),
    ("C1", "debug_protocol undeclared in lib.rs", (LIB,),
     lambda root: edit(root, LIB, "pub mod debug_protocol;\n", "")),
    ("C1", "debug_protocol_tests gated in tests/mod.rs", (TESTS_MOD,),
     lambda root: edit(root, TESTS_MOD, "mod debug_protocol_tests;\n",
                       GUI_CFG + "mod debug_protocol_tests;\n")),
    ("C1", "tool_defs moved into debug_server.rs", (PROTOCOL, SERVER),
     lambda root: (edit(root, PROTOCOL, TOOL_DEFS_FN, ""),
                   append(root, SERVER, TOOL_DEFS_FN))),
    ("C1", "parse_debug_port duplicated into debug_server.rs", (SERVER,),
     lambda root: append(root, SERVER, "fn parse_debug_port(_: &str) -> Option<u16> { None }\n")),
    ("C2", "#[test] in debug_server.rs", (SERVER,),
     lambda root: append(root, SERVER, "#[test] fn seeded() {}\n")),
    ("C2", "#[tokio::test] in debug_server.rs", (SERVER,),
     lambda root: append(root, SERVER, "#[tokio::test] async fn seeded() {}\n")),
    ("C2", "#[cfg(test)] mod tests in debug_server.rs", (SERVER,),
     lambda root: append(root, SERVER, "#[cfg(test)]\nmod tests {}\n")),
    ("C2", "#[test] in a debug_server submodule file", (f"{GUI_SRC}/debug_server/extra.rs",),
     lambda root: write(root, f"{GUI_SRC}/debug_server/extra.rs", "#[test] fn seeded() {}\n")),
    ("C2", "debug_server ungated in lib.rs", (LIB,),
     lambda root: edit(root, LIB, GUI_CFG + "pub mod debug_server;\n", "pub mod debug_server;\n")),
    ("C2", "debug_server.rs deleted", (SERVER,),
     lambda root: delete(root, SERVER)),
    ("C3", "use tauri in debug_protocol.rs", (PROTOCOL,),
     lambda root: append(root, PROTOCOL, "use tauri::AppHandle;\n")),
    ("C3", "#![cfg(feature = \"gui\")] in debug_protocol_tests.rs", (PROTOCOL_TESTS,),
     lambda root: write(root, PROTOCOL_TESTS,
                        '#![cfg(feature = "gui")]\n' + CONFORMING[PROTOCOL_TESTS])),
    ("C3", "gui cfg_attr in debug_protocol.rs", (PROTOCOL,),
     lambda root: edit(root, PROTOCOL, "pub fn parse_debug_port",
                       '#[cfg_attr(not(feature = "gui"), allow(dead_code))]\n'
                       "pub fn parse_debug_port")),
    ("C3", "grouped axum routing import in debug_protocol.rs", (PROTOCOL,),
     lambda root: append(root, PROTOCOL, "use axum::{Router, routing::get};\n")),
    ("C3", "DebugServerState in a debug_protocol_tests submodule file",
     (f"{GUI_SRC}/tests/debug_protocol_tests/sub.rs",),
     lambda root: write(root, f"{GUI_SRC}/tests/debug_protocol_tests/sub.rs",
                        "fn seeded(_: &crate::debug_server::DebugServerState) {}\n")),
    ("C3", "DebugBridge in debug_protocol.rs", (PROTOCOL,),
     lambda root: append(root, PROTOCOL, "pub struct Seeded(pub DebugBridge);\n")),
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

    def test_each_seeded_violation_is_flagged_at_its_file(self):
        for clause, label, paths, mutate in SEEDED_TREE_VIOLATIONS:
            with self.subTest(clause=clause, seeded=label):
                found = {(v.clause.name, v.site.path) for v in tree_violations(self.tree(mutate))}
                for path in paths:
                    self.assertIn((clause, path), found)

    def test_a_violation_prints_clause_path_and_line(self):
        root = self.tree(lambda root: append(root, SERVER, "#[test] fn seeded() {}\n"))
        printed = [str(v) for v in tree_violations(root) if v.clause is Clause.C2]
        self.assertTrue(printed, "the seeded #[test] produced no C2 violation")
        self.assertIn("C2", printed[0])
        self.assertRegex(printed[0], re.escape(SERVER) + r":[1-9][0-9]*: ")


if __name__ == "__main__":
    unittest.main()
