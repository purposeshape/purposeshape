"""
cargo_depinfo_fixture.py — writes cargo 1.96's encoded dep-info bytes for the
suites that feed synthetic records to the codec or a script reading them
(test_cargo_depinfo.py, test_seed_depinfo_relocation.py,
test_evict_dirty_target_units.py).

Deliberately independent of scripts/cargo_depinfo.py, the codec under test,
so a codec bug cannot cancel itself out in a fixture.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it,
and the suites import it via the sys.path idiom.
"""

import struct


def u32(value):
    return struct.pack("<I", value)


def sized(text):
    data = text.encode()
    return u32(len(data)) + data


def encode_depinfo(files, env=()):
    """cargo 1.96's dep-info bytes. `files` holds (path_type, path, checksum)
    with checksum None or (file_length, digest); `env` holds (key, value or
    None)."""
    parts = [u32(1), b"\xff", b"\x01", u32(len(files))]
    for path_type, path, checksum in files:
        parts += [bytes([path_type]), sized(path)]
        if checksum is None:
            parts.append(b"\x00")
        else:
            parts += [b"\x01", struct.pack("<Q", checksum[0]), sized(checksum[1])]
    parts.append(u32(len(env)))
    for key, value in env:
        parts += [sized(key), b"\x00" if value is None else b"\x01" + sized(value)]
    return b"".join(parts)
