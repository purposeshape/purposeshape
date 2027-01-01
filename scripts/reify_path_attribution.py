"""Per-path routing facts, the compile closure and the crate scope classes: the
one home of all three.

``attribute(path)`` returns a ``PathFacts``: whether the path is a C4
workspace global, the crates and the scope classes it seeds, the crates it
unions into a closure's result (a manifest's crate-DAG gate, a doc's compiled
readers), whether it is inert (documentation, configuration, or a JSON
record under plans/; the list is ``_INERT_GLOBS``), and which tree it lies in.
The facts are independent; precedence between them belongs to each consumer.
``compile_closure`` is the cargo-accurate compile closure over
``cargo metadata``. ``crate_scope_classes`` reads the scope classes each crate
declares in its own manifest, ``[package.metadata.reify-scope]``;
``ScopeClass`` lists the keys. Rules and rationale:
docs/prds/verify-scope-contract.md §3.

Consumers:
  - scripts/affected-crates-lib.sh — affected_crates, via ``attribute``;
  - scripts/occt-scope-lib.sh — _reify_compile_closure (occt_touching_set and
    affected-crates-lib.sh's affected_crates_closure), via ``closure``;
  - scripts/reify_verify/scope.py — decide_scope's planner, imports
    ``attribute`` and ``COMPILED_DOC_READERS``;
  - crates/reify-syntax/tests/common/tracked_corpus.rs — swept_ri_paths drops
    every tracked .ri this module marks ``inert``, so reify-syntax's repo-wide
    .ri sweeps follow an ``_INERT_GLOBS`` edit, via ``attribute``;
  - scripts/release-scope-lib.sh and tests/infra/harness-layout-lib.sh — the
    release-sensitive and the consolidatable crates, via ``scope-members``;
  - scripts/harness_layout.py — imports ``declared_scope_classes`` and
    ``workspace_member_dirs``;
  - tests/infra/copy_list_preflight_lib.sh — the manifests a verify sandbox
    holds, via ``scope-manifests``.

CLI, run once per consumer invocation over its whole input, never once per
path:

    attribute [--format tsv|json] < paths    one record per input line, in order
    closure [--class CLASS]... SEED... < metadata.json
                                             affected member names, one per line;
                                             --class seeds the crates declaring it
    scope-members CLASS                      crates declaring CLASS, one per line
    scope-manifests                          the workspace's manifests, one per line

The two ``scope-`` verbs read the manifests of the checkout this file lies in,
without cargo, so they answer where cargo is absent. A declaration they cannot
read is exit 1 with one stderr line.

Stdlib-only, so the gate's /usr/bin/python3 (no dark-factory venv) runs it,
including under ``-S``.
"""

from __future__ import annotations

import argparse
import json
import sys
import tomllib
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass
from enum import StrEnum
from fnmatch import fnmatchcase
from pathlib import Path, PurePosixPath
from types import MappingProxyType
from typing import TextIO

DAG_GATE_CRATE = "reify-build-utils"


@dataclass(frozen=True)
class DocReaders:
    """The crates whose tests read one doc: seeds, whose dependents run too, and unioned crates, which
    run alone."""

    seeds: frozenset[str] = frozenset()
    unioned: frozenset[str] = frozenset()


# Every docs/ file a compiled test reads. A row makes an edit of the doc run
# Rust and the gui (scripts/reify_verify/scope.py's _classify) and puts its
# readers in the affected closure; the doc stays inert prose. Union a reader
# whose own tests open the doc: the edit changes no crate, and a seed would pull
# in everything that depends on the reader. Seed it only when its library reads
# the doc, so that its dependents read it too. tests/infra/test_verify_docs_readers.py
# derives the readers and holds this table to them, both ways. Rule:
# docs/prds/verify-scope-contract.md §3, "Docs compiled tests read".
COMPILED_DOC_READERS: Mapping[str, DocReaders] = MappingProxyType({
    "docs/reify-language-spec.md": DocReaders(
        seeds=frozenset({"reify-spec-conformance"}),
        unioned=frozenset({"tree-sitter-reify", "reify-syntax"}),
    ),
    "docs/reify-language-spec.tombstones": DocReaders(seeds=frozenset({"reify-spec-conformance"})),
    "docs/prds/v0_6/units-length-gate-completion.md": DocReaders(unioned=frozenset({"reify-cli"})),
    "docs/prds/kernel-seam-contracts.md": DocReaders(unioned=frozenset({"reify-audit"})),
    "docs/notes/old-evaluation-core-hold.toml": DocReaders(unioned=frozenset({"reify-audit"})),
    "docs/prds/struct-ctor-field-type-conformance.capability-manifest.md": DocReaders(
        unioned=frozenset({"reify-audit"})
    ),
    "docs/prds/struct-ctor-field-type-conformance.survey.md": DocReaders(unioned=frozenset({"reify-compiler"})),
})
_NO_DOC_READERS = DocReaders()


class ScopeClass(StrEnum):
    """A scope class a crate joins by declaring its key in [package.metadata.reify-scope]."""

    # Its tests or library read examples/*.ri.
    CORPUS_READER = "corpus_reader"
    # It has tests that behave differently in a release build.
    RELEASE_SENSITIVE = "release_sensitive"
    # Its integration tests follow docs/contributor/harness-layout-contract.md.
    HARNESS_CONSOLIDATABLE = "harness_consolidatable"


class Tree(StrEnum):
    CRATES = "crates"
    GUI_TAURI = "gui_tauri"
    GUI_SRC = "gui_src"
    GUI_OTHER = "gui_other"
    TESTS_INFRA = "tests_infra"
    EXAMPLES = "examples"
    OTHER = "other"


# Globs are matched with fnmatchcase: `*` spans `/` and the match is
# case-sensitive, like a bash `case` glob.
_GLOBAL_GLOBS = (
    "Cargo.toml",
    "Cargo.lock",
    ".cargo/*",
    "tree-sitter-reify/*",
    "rust-toolchain*",
)
_CRATE_MANIFEST_GLOBS = ("crates/*/Cargo.toml", "gui/src-tauri/Cargo.toml")
_CRATE_DIR_GLOB = "crates/*/*"
_GUI_CRATE_GLOB = "gui/src-tauri/*"
_GUI_CRATE = "reify-gui"
_RI_CORPUS_GLOB = "examples/*.ri"
_INERT_GLOBS = ("docs/*", "*.md", "*.yaml", "*.yml", "plans/*.json")
# First match wins.
_TREE_GLOBS: tuple[tuple[str, Tree], ...] = (
    ("crates/*", Tree.CRATES),
    (_GUI_CRATE_GLOB, Tree.GUI_TAURI),
    ("gui/src/*", Tree.GUI_SRC),
    ("gui/*", Tree.GUI_OTHER),
    ("tests/infra/*", Tree.TESTS_INFRA),
    ("examples/*", Tree.EXAMPLES),
)


@dataclass(frozen=True)
class PathFacts:
    """What one path contributes: a C4 global, closure seeds (crates by name,
    and the scope classes whose declaring crates are seeds too), crates unioned
    into the closure's result without being seeded into it, the inert class,
    and the tree the path lies in."""

    is_global: bool
    seed_crates: frozenset[str]
    seed_classes: frozenset[ScopeClass]
    unioned_crates: frozenset[str]
    inert: bool
    tree: Tree


def attribute(path: str) -> PathFacts:
    """Classify one repo-relative path."""
    return PathFacts(
        is_global=_matches_any(path, _GLOBAL_GLOBS),
        seed_crates=_seed_crates(path),
        seed_classes=_seed_classes(path),
        unioned_crates=_unioned_crates(path),
        inert=_matches_any(path, _INERT_GLOBS),
        tree=_tree(path),
    )


def _matches_any(path: str, globs: Iterable[str]) -> bool:
    return any(fnmatchcase(path, glob) for glob in globs)


def _seed_crates(path: str) -> frozenset[str]:
    """The first matching rule wins."""
    if fnmatchcase(path, _CRATE_DIR_GLOB):
        # `crates//x` matches with an empty name, which seeds nothing.
        name = path.removeprefix("crates/").split("/", 1)[0]
        return frozenset({name}) if name else frozenset()
    if fnmatchcase(path, _GUI_CRATE_GLOB):
        return frozenset({_GUI_CRATE})
    return COMPILED_DOC_READERS.get(path, _NO_DOC_READERS).seeds


def _seed_classes(path: str) -> frozenset[ScopeClass]:
    if fnmatchcase(path, _RI_CORPUS_GLOB):
        return frozenset({ScopeClass.CORPUS_READER})
    return frozenset()


def _unioned_crates(path: str) -> frozenset[str]:
    """A per-crate manifest contributes the crate-DAG gate's host crate, and a
    doc compiled tests read its unioned readers."""
    if _matches_any(path, _CRATE_MANIFEST_GLOBS):
        return frozenset({DAG_GATE_CRATE})
    return COMPILED_DOC_READERS.get(path, _NO_DOC_READERS).unioned


def _tree(path: str) -> Tree:
    for glob, tree in _TREE_GLOBS:
        if fnmatchcase(path, glob):
            return tree
    return Tree.OTHER


_TSV_EMPTY_SET = "-"


def compile_closure(metadata: dict, seeds: Iterable[str]) -> frozenset[str]:
    """The workspace members whose test compilation reaches a seed crate.

    ``metadata`` is ``cargo metadata --format-version 1`` output and seeds are
    crate NAMES; a name no package carries is skipped. A member's test
    compilation is the normal/build closure of the member itself plus that of
    each of its DIRECT dev-deps: cargo does not propagate dev-deps
    transitively. No try/except: malformed metadata raises, and each caller
    applies its own error policy.
    """
    seed_names = set(seeds)

    members = set(metadata["workspace_members"])
    id_to_name = {p["id"]: p["name"] for p in metadata["packages"]}
    name_to_ids: dict[str, list[str]] = {}
    for p in metadata["packages"]:
        name_to_ids.setdefault(p["name"], []).append(p["id"])

    # dep_kinds[].kind: null -> normal, 'build' -> build dep, 'dev' -> dev dep.
    # They must NOT be conflated: dev-deps of a transitive dep are never
    # compiled when testing a crate that only has a normal dep on it.
    adj_normal: dict[str, set[str]] = {}  # null or 'build': compiled transitively
    adj_dev: dict[str, set[str]] = {}  # 'dev': only the tested crate's DIRECT ones
    for node in metadata["resolve"]["nodes"]:
        adj_normal[node["id"]] = set()
        adj_dev[node["id"]] = set()
        for d in node["deps"]:
            kinds = {dk.get("kind") for dk in d.get("dep_kinds", [])}
            if None in kinds or "build" in kinds:
                adj_normal[node["id"]].add(d["pkg"])
            if "dev" in kinds:
                adj_dev[node["id"]].add(d["pkg"])

    def normal_closure(start: str) -> set[str]:
        """All packages reachable via normal/build edges only."""
        visited: set[str] = set()
        queue = [start]
        while queue:
            curr = queue.pop()
            if curr in visited:
                continue
            visited.add(curr)
            queue.extend(adj_normal.get(curr, []))
        return visited

    seed_ids: set[str] = set()
    for sn in seed_names:
        seed_ids.update(name_to_ids.get(sn, []))

    result = []
    for pkg_id in members:
        compiled = normal_closure(pkg_id)
        for dev_dep_id in adj_dev.get(pkg_id, []):
            compiled |= normal_closure(dev_dep_id)
        if compiled & seed_ids:
            result.append(id_to_name[pkg_id])

    return frozenset(result)


SCOPE_TABLE = "reify-scope"
ROOT_MANIFEST = "Cargo.toml"
_REPO_ROOT = Path(__file__).resolve().parent.parent
_GLOB_CHARACTERS = frozenset("*?[")


class ScopeDeclarationError(ValueError):
    """The declared scope classes cannot be read, or a class has no member."""


def declared_scope_classes(crate: str, package_metadata: Mapping | None) -> frozenset[ScopeClass]:
    """The classes one crate's [package.metadata] table declares; an omitted key is false."""
    scope = (package_metadata or {}).get(SCOPE_TABLE, {})
    if not isinstance(scope, Mapping):
        raise ScopeDeclarationError(f"{crate}: package.metadata.{SCOPE_TABLE} is not a table")
    known = [scope_class.value for scope_class in ScopeClass]
    for key, value in scope.items():
        if key not in known:
            raise ScopeDeclarationError(
                f"{crate}: package.metadata.{SCOPE_TABLE} has no key {key!r} (known: {', '.join(known)})"
            )
        if not isinstance(value, bool):
            raise ScopeDeclarationError(
                f"{crate}: package.metadata.{SCOPE_TABLE}.{key} is {value!r}, not true or false"
            )
    return frozenset(ScopeClass(key) for key, value in scope.items() if value)


def crate_scope_classes(cargo_metadata: dict) -> Mapping[str, frozenset[ScopeClass]]:
    """Every workspace member's name to the classes it declares, over `cargo metadata` output."""
    members = set(cargo_metadata["workspace_members"])
    return {
        package["name"]: declared_scope_classes(package["name"], package.get("metadata"))
        for package in cargo_metadata["packages"]
        if package["id"] in members
    }


def scope_class_members(cargo_metadata: dict, scope_class: ScopeClass) -> frozenset[str]:
    """The crates declaring ``scope_class``. Empty raises: every class has a member, so an empty
    answer means the declarations were lost, and a caller would narrow on it."""
    members = frozenset(
        crate for crate, classes in crate_scope_classes(cargo_metadata).items() if scope_class in classes
    )
    if not members:
        raise ScopeDeclarationError(
            f"no crate declares `{scope_class} = true` under [package.metadata.{SCOPE_TABLE}]"
        )
    return members


def _read_manifest(repo_root: Path, rel: str) -> dict:
    try:
        return tomllib.loads((repo_root / rel).read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise ScopeDeclarationError(f"{rel}: {error}") from error


def workspace_member_dirs(root_manifest: Mapping) -> tuple[str, ...]:
    """The directory of every package a root manifest puts in the workspace: "." when it holds a
    [package] of its own, then each [workspace].members entry. A glob entry raises: none is expanded."""
    dirs = ["."] if "package" in root_manifest else []
    for member in root_manifest.get("workspace", {}).get("members", []):
        if not isinstance(member, str) or _GLOB_CHARACTERS & set(member):
            raise ScopeDeclarationError(f"{ROOT_MANIFEST}: unsupported workspace member {member!r}")
        dirs.append(PurePosixPath(member).as_posix())
    return tuple(dict.fromkeys(dirs))


def _member_manifests(repo_root: Path) -> tuple[str, ...]:
    dirs = workspace_member_dirs(_read_manifest(repo_root, ROOT_MANIFEST))
    return tuple((PurePosixPath(member) / "Cargo.toml").as_posix() for member in dirs)


def workspace_manifests(repo_root: Path) -> tuple[str, ...]:
    """The root Cargo.toml, then each member's manifest, repo-relative."""
    return tuple(dict.fromkeys((ROOT_MANIFEST, *_member_manifests(repo_root))))


def manifest_metadata(repo_root: Path) -> dict:
    """The part of `cargo metadata` that ``crate_scope_classes`` reads, taken from the manifests."""
    packages = []
    for rel in _member_manifests(repo_root):
        package = _read_manifest(repo_root, rel).get("package", {})
        if "name" not in package:
            raise ScopeDeclarationError(f"{rel}: no package.name")
        packages.append({"id": rel, "name": package["name"], "metadata": package.get("metadata")})
    return {"workspace_members": [package["id"] for package in packages], "packages": packages}


def _tsv_set(names: frozenset[str]) -> str:
    return ",".join(sorted(names)) or _TSV_EMPTY_SET


def _tsv_record(path: str, facts: PathFacts) -> str:
    """`<is_global>\\t<inert>\\t<tree>\\t<seed_crates>\\t<seed_classes>\\t<unioned_crates>\\t<path>`:
    0/1 flags, sorted comma-joined sets (`-` when empty), path last."""
    return "\t".join(
        (
            str(int(facts.is_global)),
            str(int(facts.inert)),
            facts.tree.value,
            _tsv_set(facts.seed_crates),
            _tsv_set(facts.seed_classes),
            _tsv_set(facts.unioned_crates),
            path,
        )
    )


def _json_record(path: str, facts: PathFacts) -> str:
    return json.dumps(
        {
            "path": path,
            "is_global": facts.is_global,
            "inert": facts.inert,
            "tree": facts.tree.value,
            "seed_crates": sorted(facts.seed_crates),
            "seed_classes": sorted(facts.seed_classes),
            "unioned_crates": sorted(facts.unioned_crates),
        }
    )


_RECORD_FORMATS: dict[str, Callable[[str, PathFacts], str]] = {
    "tsv": _tsv_record,
    "json": _json_record,
}


def _write_attributions(
    record: Callable[[str, PathFacts], str], paths: TextIO, out: TextIO
) -> None:
    for line in paths:
        path = line.rstrip("\n")
        out.write(record(path, attribute(path)) + "\n")


def _write_closure(
    seeds: Iterable[str], classes: Iterable[ScopeClass], metadata: TextIO, out: TextIO
) -> None:
    """With no class the scope tables are not read, so a malformed one cannot
    fail a closure that does not depend on it."""
    cargo_metadata = json.load(metadata)
    all_seeds = set(seeds).union(*(scope_class_members(cargo_metadata, c) for c in classes))
    for name in sorted(compile_closure(cargo_metadata, all_seeds)):
        out.write(name + "\n")


def _write_scope_members(scope_class: ScopeClass, out: TextIO) -> None:
    for crate in sorted(scope_class_members(manifest_metadata(_REPO_ROOT), scope_class)):
        out.write(crate + "\n")


def _write_scope_manifests(out: TextIO) -> None:
    for rel in workspace_manifests(_REPO_ROOT):
        out.write(rel + "\n")


_PROG = "reify_path_attribution.py"


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog=_PROG)
    verbs = parser.add_subparsers(dest="verb", required=True)
    attribute_verb = verbs.add_parser(
        "attribute", help="per-path facts for the paths on stdin, one record per line"
    )
    attribute_verb.add_argument(
        "--format", choices=sorted(_RECORD_FORMATS), default="tsv"
    )
    attribute_verb.set_defaults(
        run=lambda args: _write_attributions(
            _RECORD_FORMATS[args.format], sys.stdin, sys.stdout
        )
    )
    closure_verb = verbs.add_parser(
        "closure",
        help="workspace members whose test compilation reaches a seed, "
        "over `cargo metadata` JSON on stdin",
    )
    closure_verb.add_argument(
        "--class", dest="classes", metavar="CLASS", action="append", default=[], type=ScopeClass,
        help="also seed every member that declares this scope class; repeatable",
    )
    closure_verb.add_argument("seeds", nargs="*", metavar="SEED")
    closure_verb.set_defaults(
        run=lambda args: _write_closure(args.seeds, args.classes, sys.stdin, sys.stdout)
    )
    members_verb = verbs.add_parser(
        "scope-members", help="the crates whose manifest declares a scope class, one per line"
    )
    members_verb.add_argument(
        "scope_class", metavar="CLASS", type=ScopeClass, help=f"one of {', '.join(ScopeClass)}"
    )
    members_verb.set_defaults(run=lambda args: _write_scope_members(args.scope_class, sys.stdout))
    manifests_verb = verbs.add_parser(
        "scope-manifests", help="the workspace's manifests, root first, one per line"
    )
    manifests_verb.set_defaults(run=lambda args: _write_scope_manifests(sys.stdout))
    args = parser.parse_args(argv)
    try:
        args.run(args)
    except ScopeDeclarationError as error:
        print(f"{_PROG}: ERROR — {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
