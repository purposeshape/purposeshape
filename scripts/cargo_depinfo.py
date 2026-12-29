"""
cargo_depinfo.py — decode and encode cargo 1.96's encoded dep-info record,
`<profile>/.fingerprint/<unit>/dep-<kind>-<name>`.

ENCODING (cargo 1.96, all integers little-endian), the only one accepted:
  u32 1, u8 0xFF, u8 version 1, u32 nfiles;
  per file: u8 type (PathType), u32 len + path, u8 has_checksum
    (1: u64 file length + u32 len + string);
  u32 nenv; per entry: u32 len + key, u8 tag (0, or 1 + u32 len + value);
  then end of file.
Anything else raises Undecodable. A header or version other than this
one raises its subclass UnknownEncoding: the mark of a cargo whose
encoding changed, not of a damaged file.
decode() keeps the env section verbatim, so encode() stays byte-exact;
env_entries() reads it into typed EnvEntry(key, value or None), raising
Undecodable on a bad tag, truncation or bytes that are not UTF-8.
"""

import enum
import struct
from dataclasses import dataclass

MAGIC = struct.pack("<IB", 1, 0xFF)
VERSION = 1


class PathType(enum.IntEnum):
    PACKAGE_ROOT = 0
    """Relative to the unit's package root."""
    TARGET_ROOT = 1
    """Relative to the target dir. A path outside the package is recorded
    absolute under this type, since cargo's TargetRootRelative join of an
    absolute path yields that path."""


class Undecodable(Exception):
    """The bytes are not a dep-info record in the encoding above."""


class UnknownEncoding(Undecodable):
    """The bytes open with another header or version than the encoding above."""


@dataclass(frozen=True)
class PathEntry:
    path_type: PathType
    path: bytes
    checksum: bytes  # the has_checksum byte and what it announces, verbatim


@dataclass(frozen=True)
class EnvEntry:
    key: str
    value: str | None  # None: the variable was unset when cargo recorded it


@dataclass(frozen=True)
class DepInfo:
    entries: tuple[PathEntry, ...]
    env: bytes  # the env section, from its count to end of file, verbatim


class Cursor:
    def __init__(self, data):
        self.data = data
        self.pos = 0

    def take(self, size):
        end = self.pos + size
        if end > len(self.data):
            raise Undecodable(f"truncated at byte {self.pos}")
        chunk = self.data[self.pos:end]
        self.pos = end
        return chunk

    def u8(self):
        return self.take(1)[0]

    def u32(self):
        return struct.unpack("<I", self.take(4))[0]

    def sized(self):
        return self.take(self.u32())


def decode_entry(cursor):
    raw_type = cursor.u8()
    try:
        path_type = PathType(raw_type)
    except ValueError:
        raise Undecodable(f"path type {raw_type}") from None
    path = cursor.sized()
    checksum_start = cursor.pos
    has_checksum = cursor.u8()
    if has_checksum == 1:
        cursor.take(8)
        cursor.sized()
    elif has_checksum != 0:
        raise Undecodable(f"has_checksum {has_checksum}")
    return PathEntry(path_type, path, cursor.data[checksum_start:cursor.pos])


def skip_env(cursor):
    for _ in range(cursor.u32()):
        cursor.sized()
        tag = cursor.u8()
        if tag == 1:
            cursor.sized()
        elif tag != 0:
            raise Undecodable(f"env value tag {tag}")


def utf8(raw, what):
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError as error:
        raise Undecodable(f"env {what} is not UTF-8: {error}") from None


def env_entries(info):
    """The entries of `info`'s verbatim env section, in record order."""
    cursor = Cursor(info.env)
    entries = []
    for _ in range(cursor.u32()):
        key = utf8(cursor.sized(), "key")
        tag = cursor.u8()
        if tag == 1:
            value = utf8(cursor.sized(), f"value of {key}")
        elif tag == 0:
            value = None
        else:
            raise Undecodable(f"env value tag {tag}")
        entries.append(EnvEntry(key, value))
    if cursor.pos != len(info.env):
        raise Undecodable(f"{len(info.env) - cursor.pos} trailing byte(s) after env")
    return tuple(entries)


def decode(data):
    cursor = Cursor(data)
    if cursor.take(len(MAGIC)) != MAGIC:
        raise UnknownEncoding("not a dep-info header")
    version = cursor.u8()
    if version != VERSION:
        raise UnknownEncoding(f"version {version}")
    entries = tuple(decode_entry(cursor) for _ in range(cursor.u32()))
    env_start = cursor.pos
    skip_env(cursor)
    if cursor.pos != len(data):
        raise Undecodable(f"{len(data) - cursor.pos} trailing byte(s)")
    return DepInfo(entries, data[env_start:])


def u32(value):
    return struct.pack("<I", value)


def encode(info):
    parts = [MAGIC, bytes([VERSION]), u32(len(info.entries))]
    for entry in info.entries:
        parts += [bytes([entry.path_type]), u32(len(entry.path)), entry.path, entry.checksum]
    parts.append(info.env)
    return b"".join(parts)
