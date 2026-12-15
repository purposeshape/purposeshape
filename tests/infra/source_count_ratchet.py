#!/usr/bin/env python3
"""Count source constructs in Rust production files against an exact baseline.

The engine behind the C7 ratchet members of PRD
docs/prds/v0_6/compiler-module-namespace.md. Every rule reads code text: a
file with its `//` comments removed. The removal is lexical, so `/* */` comments
and string, char and raw-string literals stay in code text and every rule reads
their contents as code, and a `//` inside a literal removes the rest of its line.
Production files are every *.rs under a source root except the files of a
column-0 `mod NAME;` whose attributes include `#[cfg(test)]` and no `#[path]`,
read from its own line and from the attribute and blank lines directly above
it; any other declaration shape counts as production. A counter is either a
pattern counter, counting the production lines on which a match of its pattern
starts, or a crate-root path counter, counting the production lines on which a
`crate::` path head names an item the crate root binds by `use`. A count above
or below its baseline row is a violation.
"""

from __future__ import annotations

import re
from bisect import bisect_right
from collections import defaultdict
from collections.abc import Iterator, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from types import MappingProxyType
from typing import Protocol


class RatchetInputError(Exception):
    """An input the ratchet cannot trust; the message names the input."""


@dataclass(frozen=True, order=True)
class Site:
    path: str
    line: int

    def __str__(self) -> str:
        return f"{self.path}:{self.line}"


@dataclass(frozen=True)
class Counter:
    """`pattern` is searched MULTILINE over a file's whole code text, so `^` anchors
    at every line start and a match may run onto the lines that follow. `allowed`
    holds (root-relative path, stripped code of the line a match starts on)."""

    name: str
    pattern: str
    allowed: frozenset[tuple[str, str]] = frozenset()

    def sites(self, rel: str, text: str) -> Iterator[Site]:
        lines = text.split("\n")
        for match in re.finditer(self.pattern, text, re.MULTILINE):
            number = text.count("\n", 0, match.start()) + 1
            if (rel, lines[number - 1].strip()) not in self.allowed:
                yield Site(rel, number)


class SiteCounter(Protocol):
    @property
    def name(self) -> str: ...

    def sites(self, rel: str, text: str) -> Iterator[Site]: ...


IDENT = r"[A-Za-z_][A-Za-z0-9_]*"
ROOT_PATH = re.compile(rf"(?<![A-Za-z0-9_])crate\s*::\s*(\{{|{IDENT})")
LIST_HEAD = re.compile(rf"\s*({IDENT})")
LIST_SKIP = frozenset({"self", "super"})


def line_starts(text: str) -> list[int]:
    return [0, *(index + 1 for index, char in enumerate(text) if char == "\n")]


def list_heads(text: str, open_brace: int) -> Iterator[tuple[str, int]]:
    """(name, offset) of each depth-1 element head of the `{…}` at open_brace,
    the rule of scripts/assert-module-scc.py's crate_list_names."""
    depth = 0
    for index in range(open_brace, len(text)):
        char = text[index]
        if char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                return
        if depth == 1 and char in "{,":
            head = LIST_HEAD.match(text, index + 1)
            if head and head.group(1) not in LIST_SKIP:
                yield head.group(1), head.start(1)


def crate_path_heads(text: str) -> Iterator[tuple[str, int]]:
    for match in ROOT_PATH.finditer(text):
        if match.group(1) == "{":
            yield from list_heads(text, match.start(1))
        else:
            yield match.group(1), match.start(1)


@dataclass(frozen=True)
class CrateRootPathCounter:
    """Counts `crate::X` and depth-1 `crate::{X, …}` heads whose X is in `names`,
    at the line each head sits on."""

    name: str
    names: frozenset[str]

    def sites(self, rel: str, text: str) -> Iterator[Site]:
        starts: list[int] | None = None
        for head, offset in crate_path_heads(text):
            if head in self.names:
                starts = starts or line_starts(text)
                yield Site(rel, bisect_right(starts, offset))


@dataclass(frozen=True)
class UseLeaf:
    """One leaf of a flattened use tree: its full path and the name it binds,
    `_` for an underscore import, or no name for a glob leaf."""

    path: tuple[str, ...]
    binds: str | None


USE_TOKEN = re.compile(rf"\s*(::|[{{}},*]|{IDENT})")
VISIBILITY = r"pub(?:\([^)]*\))?\s+"
ATTRS = r"(?:#\[[^\]]*\]\s*)*"
USE_DECL = re.compile(rf"^{ATTRS}(?P<use>(?P<visibility>{VISIBILITY})?use\s+(?P<tree>[^;]*));",
                      re.MULTILINE)
ITEM_DECL = (rf"{ATTRS}(?P<visibility>{VISIBILITY})?(?:(?:const|async|unsafe)\s+)*"
             rf"(?:struct|enum|union|fn|const|static|type|trait|mod)\s+(?:mut\s+)?(?P<name>{IDENT})")
ITEM = re.compile(rf"^{ITEM_DECL}", re.MULTILINE)


class UseTree:
    """Recursive descent over one use declaration's tree, flattened to leaves."""

    def __init__(self, tree: str):
        self.tokens = self.tokenize(tree)
        self.index = 0

    @staticmethod
    def tokenize(tree: str) -> list[str]:
        tokens, position = [], 0
        while tree[position:].strip():
            token = USE_TOKEN.match(tree, position)
            if not token:
                raise ValueError(f"unexpected {tree[position:].strip()[:20]!r}")
            tokens.append(token.group(1))
            position = token.end()
        return tokens

    def peek(self) -> str | None:
        return self.tokens[self.index] if self.index < len(self.tokens) else None

    def take(self) -> str:
        token = self.peek()
        if token is None:
            raise ValueError("use tree ends early")
        self.index += 1
        return token

    def leaves(self) -> list[UseLeaf]:
        found = list(self.subtree(()))
        if self.peek() is not None:
            raise ValueError(f"unexpected {self.peek()!r}")
        return found

    def subtree(self, prefix: tuple[str, ...]) -> Iterator[UseLeaf]:
        path = list(prefix)
        while True:
            token = self.take()
            if token == "::":
                continue
            if token == "*":
                yield UseLeaf(tuple(path), None)
                return
            if token == "{":
                yield from self.group(tuple(path))
                return
            if not re.fullmatch(IDENT, token):
                raise ValueError(f"unexpected {token!r}")
            path.append(token)
            if self.peek() == "::":
                continue
            yield self.named(tuple(path))
            return

    def group(self, prefix: tuple[str, ...]) -> Iterator[UseLeaf]:
        while self.peek() != "}":
            yield from self.subtree(prefix)
            if self.peek() == ",":
                self.take()
            elif self.peek() != "}":
                raise ValueError(f"expected ',' or '}}', got {self.peek()!r}")
        self.take()

    def named(self, path: tuple[str, ...]) -> UseLeaf:
        binds = path[-2] if path[-1] == "self" and len(path) > 1 else path[-1]
        if self.peek() == "as":
            self.take()
            binds = self.take()
        return UseLeaf(path, binds)


def use_leaves(path: Path, text: str, visible_only: bool) -> Iterator[tuple[UseLeaf, int]]:
    """Each leaf of every column-0 use declaration in `text`, with its line;
    `visible_only` keeps only visibility-qualified declarations."""
    for declaration in USE_DECL.finditer(text):
        if visible_only and not declaration["visibility"]:
            continue
        line = text.count("\n", 0, declaration.start("use")) + 1
        try:
            leaves = UseTree(declaration["tree"]).leaves()
        except ValueError as exc:
            raise RatchetInputError(f"{path}:{line}: cannot read use tree: {exc}") from None
        for leaf in leaves:
            yield leaf, line


def readable_code(path: Path) -> str:
    try:
        return code_text(path)
    except OSError as exc:
        raise RatchetInputError(f"{path}: cannot read: {exc}") from None


def glob_module_file(src: Path, path: tuple[str, ...]) -> Path | None:
    segments = path[1:] if path[:1] in (("crate",), ("self",)) else path
    if not segments or not all(re.fullmatch(IDENT, s) and s not in LIST_SKIP for s in segments):
        return None
    candidates = (src.joinpath(*segments).with_suffix(".rs"), src.joinpath(*segments, "mod.rs"))
    return next((candidate for candidate in candidates if candidate.is_file()), None)


def glob_items(src: Path, lib_rs: Path, leaf: UseLeaf, line: int) -> set[str]:
    module = glob_module_file(src, leaf.path)
    if module is None:
        tried = "::".join(leaf.path) or "<empty path>"
        raise RatchetInputError(
            f"{lib_rs}:{line}: glob `{tried}::*` resolves to no module file under {src}")
    text = readable_code(module)
    items = {item["name"] for item in ITEM.finditer(text) if item["visibility"]}
    reexports = {inner.binds for inner, _ in use_leaves(module, text, visible_only=True)
                 if inner.binds is not None}
    return (items | reexports) - {"_"}


def root_use_names(src: Path) -> frozenset[str]:
    """The names a `crate::<name>` path reaches through the crate root's use
    declarations of any visibility. A glob contributes its module's
    visibility-qualified column-0 items and named re-exports, minus the names
    the crate root declares, since a declaration shadows a glob import; a glob
    re-export inside that module contributes no names."""
    lib_rs = src / "lib.rs"
    text = readable_code(lib_rs)
    declared = {item["name"] for item in ITEM.finditer(text)}
    named: set[str] = set()
    globbed: set[str] = set()
    for leaf, line in use_leaves(lib_rs, text, visible_only=False):
        if leaf.binds is None:
            globbed |= glob_items(src, lib_rs, leaf, line)
        else:
            named.add(leaf.binds)
    return frozenset((named - {"_"}) | (globbed - declared))


@dataclass(frozen=True, order=True)
class CfgTestChild:
    path: str
    declared_at: Site


@dataclass(frozen=True)
class Census:
    hits: Mapping[str, tuple[Site, ...]]
    skipped: tuple[CfgTestChild, ...]


@dataclass(frozen=True)
class BaselineRow:
    name: str
    count: int
    line: int


@dataclass(frozen=True)
class Report:
    counts: tuple[tuple[str, int], ...]
    violations: tuple[str, ...]
    skipped: tuple[CfgTestChild, ...]

    @property
    def count_lines(self) -> tuple[str, ...]:
        return tuple(f"{name} {count}" for name, count in self.counts)


ROW = re.compile(r"([a-z][a-z0-9_]*) (0|[1-9][0-9]*)")
MOD_ROOTS = frozenset({"lib.rs", "main.rs", "mod.rs"})
LINE_COMMENT = re.compile(r"//[^\n]*")
MOD_DECL = re.compile(
    r"^((?P<attributes>#\[.*\])\s*)?(pub(\([^)]*\))?\s+)?mod\s+(?P<name>[A-Za-z_][A-Za-z0-9_]*)\s*;")
ATTRIBUTE_LINE = re.compile(r"^#\[.*\]\s*$")
ATTRIBUTE_BOUNDARY = re.compile(r"(?<=\])\s*(?=#\[)")
PATH_ATTRIBUTE = re.compile(r"^#\[\s*path\s*=")


@dataclass(frozen=True)
class CfgTestModule:
    directory: Path
    declared_at: Site


def relative(root: Path, path: Path) -> str:
    return path.relative_to(root).as_posix()


def code_text(path: Path) -> str:
    return LINE_COMMENT.sub("", path.read_text(encoding="utf-8", errors="replace"))


def rust_files(src: Path) -> list[Path]:
    if not src.is_dir():
        raise RatchetInputError(f"{src}: source root is not a directory")
    return sorted(src.rglob("*.rs"))


def moddir(path: Path) -> Path:
    return path.parent if path.name in MOD_ROOTS else path.parent / path.stem


def attributes_in(text: str) -> list[str]:
    return [attribute for attribute in ATTRIBUTE_BOUNDARY.split(text.strip()) if attribute]


def attributes_above(lines: Sequence[str], index: int) -> list[str]:
    attributes: list[str] = []
    for line in reversed(lines[:index]):
        if ATTRIBUTE_LINE.match(line):
            attributes += attributes_in(line)
        elif line.strip():
            break
    return attributes


def is_cfg_test(attribute: str) -> bool:
    return re.sub(r"\s+", "", attribute) == "#[cfg(test)]"


def is_cfg_test_block(attributes: Sequence[str]) -> bool:
    return (any(is_cfg_test(attribute) for attribute in attributes)
            and not any(PATH_ATTRIBUTE.match(attribute) for attribute in attributes))


def cfg_test_declarations(lines: Sequence[str]) -> Iterator[tuple[str, int]]:
    for index, line in enumerate(lines):
        declaration = MOD_DECL.match(line)
        if declaration:
            own_line = attributes_in(declaration["attributes"] or "")
            if is_cfg_test_block([*attributes_above(lines, index), *own_line]):
                yield declaration["name"], index + 1


def cfg_test_modules(root: Path, path: Path, text: str) -> Iterator[CfgTestModule]:
    for name, line in cfg_test_declarations(text.split("\n")):
        yield CfgTestModule(moddir(path) / name, Site(relative(root, path), line))


def covering_directories(file: Path) -> Iterator[Path]:
    """Every module directory whose cfg(test) declaration covers `file`: the
    module `file` is the own file of, then each ancestor directory."""
    if file.suffix == ".rs":
        yield file.with_suffix("")
    yield from file.parents


def cfg_test_children(root: Path, texts: Mapping[Path, str]) -> tuple[CfgTestChild, ...]:
    by_directory: dict[Path, list[CfgTestModule]] = defaultdict(list)
    for path, text in texts.items():
        for module in cfg_test_modules(root, path, text):
            by_directory[module.directory].append(module)
    children = []
    for file in texts:
        covering = [module for directory in covering_directories(file)
                    for module in by_directory.get(directory, ())]
        if covering:
            outermost = min(covering, key=lambda module: len(module.directory.parts))
            children.append(CfgTestChild(relative(root, file), outermost.declared_at))
    return tuple(sorted(children))


def census(root: Path, src_roots: Sequence[Path], counters: Sequence[SiteCounter]) -> Census:
    texts = {path: code_text(path) for src in src_roots for path in rust_files(src)}
    skipped = cfg_test_children(root, texts)
    excluded = {child.path for child in skipped}
    sites: dict[str, set[Site]] = {counter.name: set() for counter in counters}
    for path, text in texts.items():
        rel = relative(root, path)
        if rel not in excluded:
            for counter in counters:
                sites[counter.name].update(counter.sites(rel, text))
    hits = {name: tuple(sorted(found)) for name, found in sites.items()}
    return Census(MappingProxyType(hits), skipped)


def baseline_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except OSError as exc:
        raise RatchetInputError(f"{path}: cannot read: {exc}") from None


def parse_row(path: Path, number: int, line: str, names: Sequence[str]) -> BaselineRow:
    row = ROW.fullmatch(line)
    if not row:
        raise RatchetInputError(f"{path}:{number}: expected '<counter> <count>', got {line!r}")
    if row.group(1) not in names:
        raise RatchetInputError(f"{path}:{number}: unknown counter '{row.group(1)}'")
    return BaselineRow(row.group(1), int(row.group(2)), number)


def load_baseline(path: Path, names: Sequence[str]) -> dict[str, BaselineRow]:
    rows: dict[str, BaselineRow] = {}
    for number, raw in enumerate(baseline_text(path).split("\n"), start=1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        row = parse_row(path, number, line, names)
        if row.name in rows:
            raise RatchetInputError(
                f"{path}:{number}: duplicate row for counter '{row.name}' "
                f"(first at line {rows[row.name].line})")
        rows[row.name] = row
    for name in names:
        if name not in rows:
            raise RatchetInputError(f"{path}: no row for counter '{name}'")
    return rows


def display(path: Path, root: Path) -> str:
    return path.relative_to(root).as_posix() if path.is_relative_to(root) else str(path)


def verdict(row: BaselineRow, sites: Sequence[Site], baseline: str) -> str | None:
    count, where = len(sites), f"{baseline}:{row.line}"
    stated = f"baseline row '{row.name} {row.count}' ({where})"
    if count > row.count:
        every_line = "\n".join(f"  {site}" for site in sites)
        return f"{row.name}: {count} counted, above {stated}; every counted line:\n{every_line}"
    if count < row.count:
        return (f"{row.name}: {count} counted, below {stated}: stale row; "
                f"lower it to '{row.name} {count}' in the same diff")
    return None


def check(root: Path, src_roots: Sequence[Path], counters: Sequence[SiteCounter],
          baseline: Path) -> Report:
    names = [counter.name for counter in counters]
    rows = load_baseline(baseline, names)
    found = census(root, src_roots, counters)
    where = display(baseline, root)
    verdicts = (verdict(rows[name], found.hits[name], where) for name in names)
    return Report(
        counts=tuple((name, len(found.hits[name])) for name in names),
        violations=tuple(violation for violation in verdicts if violation),
        skipped=found.skipped,
    )
