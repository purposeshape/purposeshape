"""
cargo_metadata_replay.py — a PATH farm whose `cargo` replays a `cargo metadata`
answer captured earlier in the same replay root (task 11384).

Two roles, one file. Imported by tests/infra/scope_record_harness.py, which
builds a replay and reads its outcomes. Run by the farm's own `cargo` wrapper
as the shim that answers each `cargo metadata` call. Not a test module, stdlib
only, and it imports nothing from tests/infra.

A call is served only when its argv is `metadata` plus flags that name no file
(the format version, lock and offline flags, --no-deps and feature selection)
including (--locked or --frozen) and (--offline or --frozen), it runs inside
the tree, and its key matches a capture. The key covers the argv, the cwd, the
cargo-relevant environment, the tree's full path listing (.git excluded) and
the bytes of every manifest, lock, toolchain and cargo-config file in the tree,
its ancestors and CARGO_HOME. A capture is the verbatim answer of a real exit-0
call under the same key; failures are never captured. An OSError or ValueError
while keying or reading the store runs the real cargo and is logged as
key-failed; any other error is a bug and fails the call. AUDIT mode always runs
the real cargo and records whether (status, stdout) matched the capture it
would have served.
"""

import base64
import collections
import dataclasses
import enum
import hashlib
import json
import os
import pwd
import shlex
import subprocess
import sys
import typing
from dataclasses import dataclass
from pathlib import Path

CONFIG = "config.json"
CALL_LOG = "calls.jsonl"
STORE = "store"
FARM = "farm"
TREE_MANIFESTS = frozenset({"Cargo.toml", "Cargo.lock", "rust-toolchain", "rust-toolchain.toml"})
CARGO_CONFIGS = ("config", "config.toml")
ANCESTOR_FILES = (
    *sorted(TREE_MANIFESTS),
    *(f".cargo/{name}" for name in CARGO_CONFIGS),
)
KEYED_ENV_PREFIXES = ("CARGO", "__CARGO", "RUST", "SCCACHE")
KEYED_ENV_NAMES = frozenset({"HOME", "PATH", "LD_LIBRARY_PATH", "LD_PRELOAD"})
LOCKED_FLAGS = frozenset({"--locked", "--frozen"})
OFFLINE_FLAGS = frozenset({"--offline", "--frozen"})
SERVABLE_SWITCHES = LOCKED_FLAGS | OFFLINE_FLAGS | {"--no-deps", "--all-features", "--no-default-features"}
SERVABLE_VALUED = frozenset({"--format-version", "--features", "-F"})
NOT_PRESENT = (FileNotFoundError, NotADirectoryError)

WRAPPER = """#!/usr/bin/env bash
farm={farm}
rest="$PATH:"
stripped=""
first=1
while [ -n "$rest" ]; do
    entry="${{rest%%:*}}"
    rest="${{rest#*:}}"
    [ "$entry" = "$farm" ] && continue
    if [ "$first" = 1 ]; then stripped="$entry"; first=0; else stripped="$stripped:$entry"; fi
done
export PATH="$stripped"
real="$(type -P cargo)" || {{ echo "cargo metadata replay: no cargo on PATH" >&2; exit 127; }}
if [ "$real" -ef "$farm/cargo" ]; then
    echo "cargo metadata replay: PATH resolves cargo back into the farm ($real)" >&2
    exit 127
fi
if [ "${{1-}}" = metadata ]; then
    exec {python} -I {shim} {root} "$real" "$@"
fi
exec "$real" "$@"
"""


class CallOutcome(enum.StrEnum):
    SERVED = "served"
    CAPTURED = "captured"
    UNCAPTURED = "uncaptured"
    KEY_FAILED = "key-failed"
    AUDIT_MATCH = "audit-match"
    AUDIT_MISMATCH = "audit-mismatch"


class ReplayMode(enum.StrEnum):
    SERVE = "serve"
    AUDIT = "audit"


@dataclass(frozen=True)
class Answer:
    status: int
    stdout: bytes
    stderr: bytes


@dataclass(frozen=True)
class CallRecord:
    """One call-log line; the error fields name a KEY_FAILED call's exception."""

    outcome: CallOutcome
    key: str | None = None
    error_type: str | None = None
    error_message: str | None = None

    @classmethod
    def failed(cls, error: Exception) -> "CallRecord":
        return cls(CallOutcome.KEY_FAILED, None, type(error).__name__, str(error))

    @classmethod
    def from_json(cls, line: str) -> "CallRecord":
        fields = json.loads(line)
        return cls(**{**fields, "outcome": CallOutcome(fields["outcome"])})


@dataclass(frozen=True)
class CargoMetadataReplay:
    root: Path
    tree: Path
    mode: ReplayMode

    @classmethod
    def build(cls, root, tree, mode=ReplayMode.SERVE) -> "CargoMetadataReplay":
        """A fresh replay: an empty store, the farm's wrapper and the config the shim reads."""
        replay = cls(Path(root).resolve(), Path(tree).resolve(), ReplayMode(mode))
        (replay.root / STORE).mkdir(parents=True)
        replay.farm.mkdir()
        config = {"tree": str(replay.tree), "mode": replay.mode.value}
        (replay.root / CONFIG).write_text(json.dumps(config), encoding="utf-8")
        wrapper = replay.farm / "cargo"
        wrapper.write_text(
            WRAPPER.format(
                farm=shlex.quote(str(replay.farm)),
                python=shlex.quote(sys.executable),
                shim=shlex.quote(str(Path(__file__).resolve())),
                root=shlex.quote(str(replay.root)),
            ),
            encoding="utf-8",
        )
        wrapper.chmod(0o755)
        return replay

    @classmethod
    def load(cls, root) -> "CargoMetadataReplay":
        config = json.loads((Path(root) / CONFIG).read_text(encoding="utf-8"))
        return cls(Path(root), Path(config["tree"]), ReplayMode(config["mode"]))

    @property
    def farm(self) -> Path:
        return self.root / FARM

    def env(self, env) -> dict:
        """A new dict: `env` with the farm first on PATH."""
        return {**env, "PATH": f"{self.farm}{os.pathsep}{env.get('PATH', os.defpath)}"}

    def calls(self) -> tuple:
        log = self.root / CALL_LOG
        if not log.exists():
            return ()
        return tuple(CallRecord.from_json(line) for line in log.read_text(encoding="utf-8").splitlines())

    def outcomes(self) -> tuple:
        return tuple(call.outcome for call in self.calls())

    def summary(self) -> str:
        counts = collections.Counter(self.outcomes())
        total = sum(counts.values())
        served = counts[CallOutcome.SERVED]
        line = (
            f"cargo metadata replay: {total} calls, {total - served} real "
            f"({counts[CallOutcome.CAPTURED]} captured, {counts[CallOutcome.UNCAPTURED]} uncaptured, "
            f"{counts[CallOutcome.KEY_FAILED]} key-failed), {served} served"
        )
        if self.mode is ReplayMode.AUDIT:
            match, mismatch = counts[CallOutcome.AUDIT_MATCH], counts[CallOutcome.AUDIT_MISMATCH]
            line += f", {match + mismatch} audited ({match} match, {mismatch} mismatch)"
        return line

    def capture_path(self, key: str) -> Path:
        return self.root / STORE / f"{key}.json"

    def read_capture(self, key: str):
        """The capture under `key`, or None when there is none."""
        try:
            record = json.loads(self.capture_path(key).read_text(encoding="utf-8"))
        except FileNotFoundError:
            return None
        return Answer(
            record["status"], base64.b64decode(record["stdout"]), base64.b64decode(record["stderr"])
        )

    def publish(self, key: str, answer: Answer) -> bool:
        """Store `answer` under `key` atomically; False when the store refused the write."""
        record = {
            "status": answer.status,
            "stdout": base64.b64encode(answer.stdout).decode("ascii"),
            "stderr": base64.b64encode(answer.stderr).decode("ascii"),
        }
        final = self.capture_path(key)
        partial = final.with_name(f"{final.name}.{os.getpid()}.partial")
        try:
            partial.write_text(json.dumps(record), encoding="utf-8")
            os.replace(partial, final)
        except OSError:
            partial.unlink(missing_ok=True)
            return False
        return True

    def key(self, argv, environ, cwd: Path):
        """The sha256 a capture is stored under, or None when this call is never served."""
        if not servable(argv) or not cwd.is_relative_to(self.tree):
            return None
        payload = {
            "argv": argv,
            "cwd": str(cwd),
            "env": {name: value for name, value in environ.items() if is_keyed(name)},
            "tree": tree_state(self.tree),
            "ancestors": {str(parent): file_digests(parent, ANCESTOR_FILES) for parent in self.tree.parents},
            "cargo_home": file_digests(cargo_home(environ, cwd), CARGO_CONFIGS),
        }
        return hashlib.sha256(json.dumps(payload, sort_keys=True).encode("ascii")).hexdigest()

    def settle(self, key: str, capture, answer: Answer) -> CallOutcome:
        """The outcome of a real call under `key`, publishing its answer when it is the first exit-0 one."""
        if capture is not None:
            same = (answer.status, answer.stdout) == (capture.status, capture.stdout)
            return CallOutcome.AUDIT_MATCH if same else CallOutcome.AUDIT_MISMATCH
        if answer.status == 0 and self.publish(key, answer):
            return CallOutcome.CAPTURED
        return CallOutcome.UNCAPTURED


def servable(argv) -> bool:
    """`metadata` plus allowlisted flags only, none naming a file, with a lock flag and an offline flag."""
    if not argv or argv[0] != "metadata":
        return False
    switches = set()
    tokens = iter(argv[1:])
    for token in tokens:
        name, equals, _ = token.partition("=")
        if token in SERVABLE_SWITCHES:
            switches.add(token)
        elif token in SERVABLE_VALUED:
            value = next(tokens, None)
            if value is None or value.startswith("-"):
                return False
        elif not (equals and name.startswith("--") and name in SERVABLE_VALUED):
            return False
    return bool(switches & LOCKED_FLAGS) and bool(switches & OFFLINE_FLAGS)


def is_keyed(name: str) -> bool:
    return name.startswith(KEYED_ENV_PREFIXES) or name in KEYED_ENV_NAMES


def digest(path: Path):
    """sha256 of the bytes at `path`, or None when nothing is there."""
    try:
        return hashlib.sha256(path.read_bytes()).hexdigest()
    except NOT_PRESENT:
        return None


def file_digests(directory: Path, names) -> dict:
    return {name: digest(directory / name) for name in names}


def is_cargo_file(relative: str) -> bool:
    parent, _, name = relative.rpartition("/")
    in_cargo_dir = parent == ".cargo" or parent.endswith("/.cargo")
    return name in TREE_MANIFESTS or (in_cargo_dir and name in CARGO_CONFIGS)


def tree_listing(tree: Path) -> list:
    """Every entry under `tree` but .git, sorted, as [path, kind, symlink target]."""
    entries = []
    pending = [""]
    while pending:
        relative = pending.pop()
        with os.scandir(tree / relative) as listing:
            for entry in listing:
                if entry.name == ".git":
                    continue
                path = f"{relative}/{entry.name}" if relative else entry.name
                entries.append([path, *entry_kind(entry)])
                if entry.is_dir(follow_symlinks=False):
                    pending.append(path)
    return sorted(entries)


def entry_kind(entry: os.DirEntry) -> tuple:
    if entry.is_symlink():
        return "symlink", os.readlink(entry.path)
    if entry.is_dir(follow_symlinks=False):
        return "dir", ""
    if entry.is_file(follow_symlinks=False):
        return "file", ""
    return "other", ""


def tree_state(tree: Path) -> dict:
    listing = tree_listing(tree)
    digests = {path: digest(tree / path) for path, _, _ in listing if is_cargo_file(path)}
    return {"listing": listing, "digests": digests}


def cargo_home(environ, cwd: Path) -> Path:
    if environ.get("CARGO_HOME"):
        return cwd / environ["CARGO_HOME"]
    home = environ.get("HOME") or pwd.getpwuid(os.getuid()).pw_dir
    return Path(home) / ".cargo"


def caller_environ() -> dict:
    """The environment this process was exec'd with: /proc/self/environ, not os.environ (PEP 538)."""
    raw = Path("/proc/self/environ").read_bytes()
    pairs = (item.split(b"=", 1) for item in raw.split(b"\0") if b"=" in item)
    return {os.fsdecode(name): os.fsdecode(value) for name, value in pairs}


def run_real(real: str, argv, environ) -> Answer:
    proc = subprocess.run([real, *argv], env=environ, capture_output=True)
    status = proc.returncode if proc.returncode >= 0 else 128 - proc.returncode
    return Answer(status, proc.stdout, proc.stderr)


def emit(answer: Answer) -> int:
    sys.stdout.buffer.write(answer.stdout)
    sys.stdout.flush()
    sys.stderr.buffer.write(answer.stderr)
    sys.stderr.flush()
    return answer.status


def record(root, call: CallRecord):
    """Append one line for this call to the root's call log; a failed write never fails the call."""
    line = json.dumps(dataclasses.asdict(call)) + "\n"
    try:
        fd = os.open(Path(root) / CALL_LOG, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
        try:
            os.write(fd, line.encode("utf-8"))
        finally:
            os.close(fd)
    except OSError as error:
        print(f"cargo metadata replay: call log not written ({error})", file=sys.stderr)


def pass_through(root, call: CallRecord, real: str, argv, environ) -> typing.NoReturn:
    record(root, call)
    os.execve(real, [real, *argv], environ)


def main(argv) -> int:
    """The shim: argv is the replay root, the real cargo, then cargo's own argv."""
    root, real, *cargo_argv = argv
    environ = caller_environ()
    try:
        replay = CargoMetadataReplay.load(root)
        key = replay.key(cargo_argv, environ, Path.cwd())
        capture = None if key is None else replay.read_capture(key)
    except (OSError, ValueError) as error:
        pass_through(root, CallRecord.failed(error), real, cargo_argv, environ)
    if key is None:
        pass_through(root, CallRecord(CallOutcome.UNCAPTURED), real, cargo_argv, environ)
    if capture is not None and replay.mode is ReplayMode.SERVE:
        record(root, CallRecord(CallOutcome.SERVED, key))
        return emit(capture)
    answer = run_real(real, cargo_argv, environ)
    record(root, CallRecord(replay.settle(key, capture, answer), key))
    return emit(answer)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
