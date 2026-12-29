#!/usr/bin/env python3
"""
test_cargo_depinfo.py — stdlib unittest for scripts/cargo_depinfo.py, the
codec for cargo 1.96's encoded dep-info that the seed's relocator and the
promote's evictor both import (task 9712).

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, and the evictor's
wrapper, tests/infra/test_evict_dirty_target_units.sh, runs this suite too.

Records come from cargo_depinfo_fixture.encode_depinfo, an encoder written
independently of the codec, so a codec bug cannot cancel itself out.
"""

import dataclasses
import struct
import sys
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
sys.path.insert(0, str(INFRA_DIR.parents[1] / "scripts"))
import cargo_depinfo  # noqa: E402
from cargo_depinfo_fixture import encode_depinfo  # noqa: E402

PathType = cargo_depinfo.PathType

DIGEST = "sha256=" + "ab" * 32
FILES = [
    (PathType.PACKAGE_ROOT, "src/lib.rs", None),
    (PathType.TARGET_ROOT, "/ws/inc/src/../../shared/other.txt", None),
    (PathType.TARGET_ROOT, "release/build/inc-0123456789abcdef/out/gen.rs", (1234, DIGEST)),
    (PathType.PACKAGE_ROOT, "data/value.txt", (0, "")),
]
ENV = [("CARGO_PKG_NAME", "inc"), ("REIFY_UNSET", None), ("EMPTY", "")]
HEADER_AND_FILE_COUNT = 10  # u32 1, u8 0xFF, u8 version, u32 nfiles


def checksum_bytes(checksum):
    """What a has_checksum byte announces, as cargo writes it."""
    if checksum is None:
        return b"\x00"
    length, digest = checksum
    data = digest.encode()
    return b"\x01" + struct.pack("<QI", length, len(data)) + data


def env_section(env):
    return encode_depinfo([], env)[HEADER_AND_FILE_COUNT:]


class Decode(unittest.TestCase):
    def test_each_entry_keeps_its_path_type_path_and_checksum(self):
        info = cargo_depinfo.decode(encode_depinfo(FILES, ENV))

        self.assertEqual(
            [(entry.path_type, entry.path, entry.checksum) for entry in info.entries],
            [(path_type, path.encode(), checksum_bytes(checksum))
             for path_type, path, checksum in FILES])
        self.assertEqual([type(entry.path_type) for entry in info.entries],
                         [PathType] * len(FILES))

    def test_the_env_section_is_kept_verbatim(self):
        for env in [ENV, []]:
            with self.subTest(env=env):
                info = cargo_depinfo.decode(encode_depinfo(FILES, env))

                self.assertEqual(info.env, env_section(env))

    def test_a_record_with_no_files(self):
        info = cargo_depinfo.decode(encode_depinfo([], ENV))

        self.assertEqual(info.entries, ())


class RoundTrip(unittest.TestCase):
    def test_encode_reproduces_the_bytes_decode_read(self):
        cases = {
            "files, checksums and env": (FILES, ENV),
            "no env": (FILES, []),
            "no files": ([], ENV),
            "empty": ([], []),
        }
        for case, (files, env) in cases.items():
            with self.subTest(case):
                data = encode_depinfo(files, env)

                self.assertEqual(cargo_depinfo.encode(cargo_depinfo.decode(data)), data)

    def test_a_replaced_path_is_encoded_with_its_own_length(self):
        moved = "/a/much/longer/root/than/before/shared/other.txt"
        info = cargo_depinfo.decode(encode_depinfo(FILES, ENV))
        entries = list(info.entries)
        entries[1] = dataclasses.replace(entries[1], path=moved.encode())

        data = cargo_depinfo.encode(dataclasses.replace(info, entries=tuple(entries)))

        files = list(FILES)
        files[1] = (PathType.TARGET_ROOT, moved, None)
        self.assertEqual(data, encode_depinfo(files, ENV))


def with_byte(data, at, value):
    return data[:at] + bytes([value]) + data[at + 1:]


class Rejects(unittest.TestCase):
    """A header or version other than cargo 1.96's is UnknownEncoding, the
    mark of a changed encoding; any other damage is plain Undecodable."""

    VALID = encode_depinfo([(PathType.PACKAGE_ROOT, "src/lib.rs", None)], [("K", "v")])
    PATH_TYPE_AT = HEADER_AND_FILE_COUNT
    HAS_CHECKSUM_AT = PATH_TYPE_AT + 1 + 4 + len("src/lib.rs")
    ENV_TAG_AT = HAS_CHECKSUM_AT + 1 + 4 + 4 + len("K")

    def test_another_header_or_version_is_an_unknown_encoding(self):
        cases = {
            "wrong header": with_byte(self.VALID, 0, 2),
            "no 0xFF marker": with_byte(self.VALID, 4, 0),
            "version byte 2": with_byte(self.VALID, 5, 2),
            "version byte 0": with_byte(self.VALID, 5, 0),
        }
        for case, data in cases.items():
            with self.subTest(case):
                with self.assertRaises(cargo_depinfo.UnknownEncoding):
                    cargo_depinfo.decode(data)

    def test_damage_after_a_known_header_is_not_an_unknown_encoding(self):
        cases = {
            "empty": b"",
            "truncated in the header": self.VALID[:3],
            "truncated mid-path": self.VALID[:self.HAS_CHECKSUM_AT - 3],
            "truncated mid-checksum": encode_depinfo(
                [(PathType.PACKAGE_ROOT, "src/lib.rs", (7, DIGEST))])[:-10],
            "path type 2": with_byte(self.VALID, self.PATH_TYPE_AT, 2),
            "has_checksum 2": with_byte(self.VALID, self.HAS_CHECKSUM_AT, 2),
            "env value tag 2": with_byte(self.VALID, self.ENV_TAG_AT, 2),
            "trailing bytes": self.VALID + b"\x00",
        }
        for case, data in cases.items():
            with self.subTest(case):
                with self.assertRaises(cargo_depinfo.Undecodable) as raised:
                    cargo_depinfo.decode(data)

                self.assertNotIsInstance(raised.exception, cargo_depinfo.UnknownEncoding)

    def test_the_offsets_above_land_on_the_fields_they_name(self):
        self.assertEqual(self.VALID[self.PATH_TYPE_AT], PathType.PACKAGE_ROOT)
        self.assertEqual(self.VALID[self.HAS_CHECKSUM_AT], 0)
        self.assertEqual(self.VALID[self.ENV_TAG_AT], 1)
        self.assertEqual(self.VALID[self.ENV_TAG_AT - 1:self.ENV_TAG_AT], b"K")


class EnvEntries(unittest.TestCase):
    """env_entries decodes the verbatim env section into typed entries; the
    section itself stays verbatim, so encode() is still byte-exact."""

    VALID = Rejects.VALID
    KEY_AT = Rejects.ENV_TAG_AT - 1
    VALUE_AT = len(Rejects.VALID) - 1

    def test_entries_come_in_record_order_with_unset_values_as_none(self):
        info = cargo_depinfo.decode(encode_depinfo(FILES, ENV))

        entries = cargo_depinfo.env_entries(info)

        self.assertEqual(entries, (
            cargo_depinfo.EnvEntry("CARGO_PKG_NAME", "inc"),
            cargo_depinfo.EnvEntry("REIFY_UNSET", None),
            cargo_depinfo.EnvEntry("EMPTY", ""),
        ))
        self.assertIsInstance(entries, tuple)

    def test_an_empty_env_section_gives_no_entries(self):
        info = cargo_depinfo.decode(encode_depinfo(FILES, []))

        self.assertEqual(cargo_depinfo.env_entries(info), ())

    def test_an_entry_is_frozen(self):
        entry = cargo_depinfo.EnvEntry("K", "v")

        with self.assertRaises(dataclasses.FrozenInstanceError):
            entry.key = "L"

    def test_bytes_that_are_not_utf8_are_damage_not_an_unknown_encoding(self):
        self.assertEqual(self.VALID[self.KEY_AT:self.KEY_AT + 1], b"K")
        self.assertEqual(self.VALID[self.VALUE_AT:], b"v")
        cases = {
            "key": with_byte(self.VALID, self.KEY_AT, 0xFF),
            "value": with_byte(self.VALID, self.VALUE_AT, 0xFF),
        }
        for case, data in cases.items():
            with self.subTest(case):
                info = cargo_depinfo.decode(data)

                with self.assertRaises(cargo_depinfo.Undecodable) as raised:
                    cargo_depinfo.env_entries(info)

                self.assertNotIsInstance(raised.exception, cargo_depinfo.UnknownEncoding)

    def test_a_damaged_section_handed_in_directly_is_undecodable(self):
        good = cargo_depinfo.decode(self.VALID)
        cases = {
            "bad tag": good.env[:-6] + b"\x02" + good.env[-5:],
            "truncated": good.env[:-2],
            "trailing bytes": good.env + b"\x00",
        }
        for case, env in cases.items():
            with self.subTest(case):
                info = dataclasses.replace(good, env=env)

                with self.assertRaises(cargo_depinfo.Undecodable) as raised:
                    cargo_depinfo.env_entries(info)

                self.assertNotIsInstance(raised.exception, cargo_depinfo.UnknownEncoding)

    def test_the_record_still_round_trips_after_env_entries(self):
        data = encode_depinfo(FILES, ENV)
        info = cargo_depinfo.decode(data)

        cargo_depinfo.env_entries(info)

        self.assertEqual(cargo_depinfo.encode(info), data)


if __name__ == "__main__":
    unittest.main()
