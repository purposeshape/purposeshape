"""auditscope — which paths feed reify-audit's PTODO, PDIAG, PDOCCOVER and PDROP ratchets (S18 φ).

The rules have one home, crates/reify-audit/scope-predicates.toml, which
reify-audit embeds and this module reads. The file's header gives the grammar.
parse refuses whatever the Rust reader (crates/reify-audit/src/scope_predicates.rs)
refuses, each table's own examples included, so an edit the two would read
differently is refused rather than followed.

A file that cannot be read or is refused fails WIDE (contract C5): load then
answers that every path feeds every ratchet, with one warning.
"""

import tomllib
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

from reify_verify.bashcall import DataFile, DataFileUnreadable
from reify_verify.diagnostics import WARNING

SCOPE_PREDICATES = DataFile("crates/reify-audit/scope-predicates.toml")

_PTODO_LANGUAGES = ("rust", "slash-comment", "hash-comment")
_EXAMPLES = ("examples_inside", "examples_outside")


class InvalidScopeFile(Exception):
    """The scope file breaks an invariant; the message names the table, the key and the value."""


@dataclass(frozen=True)
class TestPathRule:
    """The [test_path] table: the one production/test line."""

    contains: tuple[str, ...]
    ends_with: tuple[str, ...]

    def holds(self, path: str) -> bool:
        rooted = f"/{path}"
        return any(part in rooted for part in self.contains) or rooted.endswith(self.ends_with)


@dataclass(frozen=True)
class PathScope:
    """One path scope; excluded_test_path is the [test_path] rule when the scope excludes test paths."""

    roots: tuple[str, ...]
    extensions: tuple[str, ...]
    exclude_prefixes: tuple[str, ...]
    excluded_test_path: TestPathRule | None

    def contains(self, path: str) -> bool:
        return (
            path.endswith(self.extensions)
            and any(_is_under(root, path) for root in self.roots)
            and not path.startswith(self.exclude_prefixes)
            and not (self.excluded_test_path and self.excluded_test_path.holds(path))
        )


def _is_under(root: str, path: str) -> bool:
    """`path` lies below the directory `root` names, segment by segment."""
    above = root.removesuffix("/").split("/")
    segments = path.split("/")
    return len(segments) > len(above) and all(a in ("*", s) for a, s in zip(above, segments))


@dataclass(frozen=True)
class AuditScopes:
    """What the scope file declares, and which paths feed each ratchet."""

    ptodo_extensions: tuple[str, ...]
    pdiag_baseline: str
    pdiag_swept: PathScope
    pdoccover_files: tuple[str, ...]
    pdoccover_scopes: tuple[PathScope, ...]
    pdrop_baseline: str
    stdlib_census: PathScope
    declaration_scope: PathScope

    def ptodo_swept(self, path: str) -> bool:
        return path.lower().endswith(self.ptodo_extensions)

    def pdiag_input(self, path: str) -> bool:
        return path == self.pdiag_baseline or self.pdiag_swept.contains(path)

    def pdoccover_input(self, path: str) -> bool:
        return path in self.pdoccover_files or any(scope.contains(path) for scope in self.pdoccover_scopes)

    def pdrop_input(self, path: str) -> bool:
        return (
            path == self.pdrop_baseline
            or self.stdlib_census.contains(path)
            or self.declaration_scope.contains(path)
        )


class EveryPath:
    """AuditScopes' four answers when the file is unusable: every path feeds every ratchet."""

    def ptodo_swept(self, path: str) -> bool:
        return True

    pdiag_input = pdoccover_input = pdrop_input = ptodo_swept


def load(repo_root: Path) -> tuple[AuditScopes | EveryPath, tuple[str, ...]]:
    """The scopes the tree's file declares, and the stderr lines reading it produced."""
    try:
        return parse(SCOPE_PREDICATES.read_text(repo_root)), ()
    except DataFileUnreadable as err:
        fault = str(err)
    except InvalidScopeFile as err:
        fault = f"{SCOPE_PREDICATES.path} is invalid ({err})"
    return EveryPath(), (
        f"{WARNING}{fault} — every changed path counts as an input of the PTODO, PDIAG, PDOCCOVER "
        "and PDROP ratchets (fail wide, contract C5)",
    )


def parse(text: str) -> AuditScopes:
    """The scopes `text` declares; a text that breaks an invariant raises InvalidScopeFile."""
    try:
        document = tomllib.loads(text)
    except tomllib.TOMLDecodeError as err:
        raise InvalidScopeFile(f"not TOML: {err}") from err
    top = ("ptodo", "test_path", "pdiag", "pdoccover", "pdrop", "stdlib_census", "declaration_scope")
    file = _Table("the file", document, top)
    pdiag = file.table("pdiag", ("baseline", "swept"))
    pdoccover = file.table("pdoccover", ("census", "baseline", "chunks", "oracle"))
    pdrop = file.table("pdrop", ("baseline",))
    test_path = _test_path_rule(file.table("test_path", ("contains", "ends_with", *_EXAMPLES)))
    oracles = pdoccover.items("oracle")
    return AuditScopes(
        ptodo_extensions=_ptodo_extensions(file.table("ptodo", ("swept_extensions",))),
        pdiag_baseline=_file_path("pdiag.baseline", pdiag.text("baseline")),
        pdiag_swept=_path_scope("pdiag.swept", pdiag.values["swept"], test_path),
        pdoccover_files=(
            *(_file_path("pdoccover.census", path) for path in pdoccover.texts("census")),
            _file_path("pdoccover.baseline", pdoccover.text("baseline")),
        ),
        pdoccover_scopes=(
            _path_scope("pdoccover.chunks", pdoccover.values["chunks"], test_path),
            *(_path_scope(f"pdoccover.oracle[{n}]", oracle, test_path) for n, oracle in enumerate(oracles)),
        ),
        pdrop_baseline=_file_path("pdrop.baseline", pdrop.text("baseline")),
        stdlib_census=_path_scope("stdlib_census", file.values["stdlib_census"], test_path),
        declaration_scope=_path_scope("declaration_scope", file.values["declaration_scope"], test_path),
    )


class _Table:
    """One TOML table holding exactly its schema's keys, read by type."""

    def __init__(self, name: str, values: object, required: tuple[str, ...], optional: tuple[str, ...] = ()):
        if not isinstance(values, dict):
            raise InvalidScopeFile(f"{name} is not a table: {values!r}")
        for key in required:
            if key not in values:
                raise InvalidScopeFile(f"{name} has no {key}")
        for key in values:
            if key not in (*required, *optional):
                raise InvalidScopeFile(f"{name} has an unknown key {key!r}")
        self.name = name
        self.values = values

    def table(self, key: str, required: tuple[str, ...]) -> "_Table":
        return _Table(key, self.values[key], required)

    def text(self, key: str) -> str:
        value = self.values[key]
        if not isinstance(value, str):
            raise InvalidScopeFile(f"{self.name} {key} is not a string: {value!r}")
        return value

    def items(self, key: str) -> list:
        """A list that holds something."""
        value = self.values[key]
        if not isinstance(value, list):
            raise InvalidScopeFile(f"{self.name} {key} is not a list: {value!r}")
        if not value:
            raise InvalidScopeFile(f"{self.name} {key} is empty")
        return value

    def texts(self, key: str) -> tuple[str, ...]:
        """A list that holds strings, at least one."""
        return tuple(self._strings(key, self.items(key)))

    def optional_texts(self, key: str) -> tuple[str, ...]:
        """A list of strings that may be empty or absent."""
        return () if self.values.get(key, []) == [] else self.texts(key)

    def flag(self, key: str) -> bool:
        """An optional boolean, false when absent."""
        value = self.values.get(key, False)
        if not isinstance(value, bool):
            raise InvalidScopeFile(f"{self.name} {key} is not a boolean: {value!r}")
        return value

    def _strings(self, key: str, items: list) -> list[str]:
        for item in items:
            if not isinstance(item, str):
                raise InvalidScopeFile(f"{self.name} {key} holds {item!r}, which is not a string")
        return items


def _ptodo_extensions(table: _Table) -> tuple[str, ...]:
    extensions: list[str] = []
    for item in table.items("swept_extensions"):
        row = _Table("ptodo swept_extensions row", item, ("extension", "language"))
        extension = _extension("ptodo", row.text("extension"))
        if extension != extension.lower():
            raise InvalidScopeFile(f"ptodo extension {extension!r} is not lower-case")
        if extension in extensions:
            raise InvalidScopeFile(f"ptodo extension {extension!r} is listed twice")
        if row.text("language") not in _PTODO_LANGUAGES:
            raise InvalidScopeFile(f"ptodo language {row.text('language')!r} is not one of {_PTODO_LANGUAGES}")
        extensions.append(extension)
    return tuple(extensions)


def _test_path_rule(table: _Table) -> TestPathRule:
    rule = TestPathRule(table.texts("contains"), table.texts("ends_with"))
    _check_examples(table, rule.holds)
    return rule


def _path_scope(name: str, values: object, test_path: TestPathRule) -> PathScope:
    table = _Table(name, values, ("roots", "extensions", *_EXAMPLES), ("exclude_prefixes", "exclude_test_paths"))
    scope = PathScope(
        roots=tuple(_root(name, root) for root in table.texts("roots")),
        extensions=tuple(_extension(name, extension) for extension in table.texts("extensions")),
        exclude_prefixes=table.optional_texts("exclude_prefixes"),
        excluded_test_path=test_path if table.flag("exclude_test_paths") else None,
    )
    _check_examples(table, scope.contains)
    return scope


def _root(table: str, root: str) -> str:
    """A repo-relative directory prefix whose every `*` is a whole segment."""
    partial_star = any("*" in segment and segment != "*" for segment in root.split("/"))
    if not root.endswith("/") or root.startswith("/") or partial_star:
        raise InvalidScopeFile(
            f"{table} root {root!r} is not a repo-relative directory ending in '/' whose every '*' is a whole segment"
        )
    return root


def _extension(table: str, extension: str) -> str:
    """One `.` and a name, so no extension is a suffix of another."""
    name = extension.removeprefix(".")
    if name == extension or not name or "." in name or "/" in name:
        raise InvalidScopeFile(f"{table} extension {extension!r} is not one '.' and a name without '.' or '/'")
    return extension


def _file_path(key: str, path: str) -> str:
    """One repo-relative file."""
    if not path or path.startswith("/") or path.endswith("/") or "*" in path:
        raise InvalidScopeFile(f"{key} {path!r} does not name one repo-relative file")
    return path


def _check_examples(table: _Table, holds: Callable[[str], bool]) -> None:
    for key, expected in zip(_EXAMPLES, (True, False)):
        for path in table.texts(key):
            if holds(path) is not expected:
                raise InvalidScopeFile(f"{table.name} {key} lists {path!r}, which the table contradicts")
