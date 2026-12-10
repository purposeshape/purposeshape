//! Opt-in trait for `ComputeNode` output value types that may be persisted
//! across sessions in the on-disk cache.
//!
//! Moved here from `reify-eval::persistent_cache` during task γ (#3834) to
//! break the `reify-shell-extract → reify-eval` dependency cycle introduced
//! when `impl PersistentlyCacheable for ShellExtractionResult` needed to live
//! in the same crate as `ShellExtractionResult` (orphan rule). Moving the
//! trait declaration to this leaf crate (`reify-core`, B1 invariant: zero
//! `reify-*` deps) satisfies the orphan rule while keeping the 700-line impl
//! block co-located with its struct in `reify-shell-extract`.
//!
//! Consumers import the trait from `reify_core::persistent_cache`.
//!
//! # B1 invariant
//!
//! This file MUST NOT import any `reify-*` crate. The trait body uses only
//! `std::io::{Read, Write}` and the `Sized` bound.

use std::io::{self, Read, Write};

/// Opt-in trait for `ComputeNode` output value types that may be persisted
/// across sessions in the on-disk cache.
///
/// Implementations are responsible for byte-deterministic, round-trip-stable
/// encoding of their state. The cache layer dispatches on the concrete type
/// per cache key, so this trait is **not** object-safe.
pub trait PersistentlyCacheable: Sized {
    /// On-disk-layout version. Bumped when the encoding format changes,
    /// independently of any `engine_version_hash` (which invalidates result
    /// semantics rather than the wire format).
    ///
    /// **Wire-format contract:** the version of the underlying byte-encoder
    /// library (e.g. `bincode`) is part of the wire-format contract for any
    /// implementation of this trait. Any release of the encoder library whose
    /// default encoding could change — for `bincode`, that includes even a
    /// minor bump past the current `=1.3` pin — MUST be accompanied by a
    /// `FORMAT_VERSION` bump in the same commit. See
    /// `ELASTIC_RESULT_FORMAT_VERSION` for the bincode/zstd specifics.
    ///
    /// Associated const (no `&self`) so the cache layer can read the format
    /// version directly from the type — keying entries by `(TypeId, FORMAT_VERSION)`
    /// without first materialising a value.
    const FORMAT_VERSION: u32;

    /// Serialize `self` to `w`. Encoding must be byte-deterministic for any
    /// given value (re-serializing a deserialized value must yield the
    /// identical byte sequence).
    fn serialize_to_writer(&self, w: &mut impl Write) -> io::Result<()>;

    /// Deserialize a value of `Self` from `r`. The inverse of
    /// [`serialize_to_writer`](Self::serialize_to_writer); a round-trip must
    /// preserve every field bit-exactly (including NaN payloads and signed
    /// zeros for any `f64` fields).
    fn deserialize_from_reader(r: &mut impl Read) -> io::Result<Self>;

    /// Uncompressed body byte count, used to populate
    /// [`CacheEntryHeader::byte_size`] so the value is reportable by
    /// `cache stats` without decompressing the body.
    ///
    /// MUST equal the number of bytes a caller would see after decompressing
    /// the output of [`serialize_to_writer`](Self::serialize_to_writer).
    ///
    /// No default implementation — every cacheable type must answer. Pinned by
    /// `write_entry_populates_byte_size_field_with_actually_uncompressed_body_byte_count`.
    fn uncompressed_byte_size(&self) -> u64;

    /// Solve time in milliseconds, exposed to the cache layer for
    /// cost-weighted LRU eviction.
    fn solve_time_ms(&self) -> u64;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::Severity;

    /// Direct round-trip test for the `write_f64_slab` and `read_f64_slab`
    /// helpers, independent of any zstd/bincode wrapper. The slab contains
    /// values whose byte patterns expose any LE-vs-native-endian bug AND any
    /// uninitialised-byte leak: a bit-scrambled integer, NaN, ±∞, and ±0.
    #[test]
    fn write_f64_slab_then_read_f64_slab_round_trips_bit_patterns_directly() {
        let slab: Vec<f64> = vec![
            1.0_f64,
            -2.5,
            f64::from_bits(0xDEAD_BEEF_CAFE_BABE),
            f64::NAN,
            f64::INFINITY,
            -0.0,
            0.0,
        ];
        let mut buf: Vec<u8> = Vec::new();
        write_f64_slab(&mut buf, &slab).unwrap();
        // Buffer length must equal slab.len() * 8 bytes.
        assert_eq!(buf.len(), slab.len() * 8);
        // First 8 bytes must equal `1.0_f64.to_le_bytes()` — pins LE on-disk
        // byte order independent of host endianness.
        assert_eq!(&buf[..8], &1.0_f64.to_le_bytes());
        // Read back and compare bit patterns (NaN-safe: to_bits() compares raw
        // 64-bit values, so signaling-NaN payloads, signed zeros, etc. are
        // preserved exactly).
        let decoded = read_f64_slab(&mut &buf[..], slab.len()).unwrap();
        assert_eq!(decoded.len(), slab.len());
        for (d, o) in decoded.iter().zip(slab.iter()) {
            assert_eq!(d.to_bits(), o.to_bits(), "bit pattern drift");
        }
    }

    /// Pins that `read_f64_slab` fails loudly with `UnexpectedEof` on short
    /// input rather than reaching the unsafe `set_len` call. The post-condition
    /// this test verifies is that `set_len` is gated on `read_exact`'s Ok
    /// path — no partially-initialised `Vec` is ever exposed to the caller on
    /// a short read.
    #[test]
    fn read_f64_slab_returns_unexpected_eof_on_short_input() {
        // 7-byte buffer — one byte short of one f64 (which needs 8 bytes).
        // We request `len=4`, meaning 32 bytes are required, so the short-read
        // fault occurs at the very first element boundary.
        let short = [0u8; 7];
        let err = read_f64_slab(&mut &short[..], 4).expect_err("short input must return Err");
        assert_eq!(
            err.kind(),
            io::ErrorKind::UnexpectedEof,
            "expected UnexpectedEof, got {err:?}"
        );
    }

    /// Pins the empty-input edge case for the helpers: zero-length slab →
    /// zero bytes written → `read_f64_slab(_, 0)` returns `Vec::new()`.
    #[test]
    fn write_f64_slab_round_trips_empty_slice() {
        let empty: &[f64] = &[];
        let mut buf: Vec<u8> = Vec::new();
        write_f64_slab(&mut buf, empty).unwrap();
        assert_eq!(buf.len(), 0, "zero-element slab must produce zero bytes");
        let decoded = read_f64_slab(&mut &buf[..], 0).unwrap();
        assert!(
            decoded.is_empty(),
            "read of zero-length slab must return empty Vec"
        );
    }

    /// Pins the BE `chunks_exact(8) → f64::from_le_bytes` algorithm host-agnostically
    /// via a fixed byte-literal fixture. The BE branch of `read_f64_slab` is
    /// `#[cfg(target_endian = "big")]`-gated and unreachable on LE CI hosts — this test
    /// exercises the conversion-only logic on any host by calling the helper directly with
    /// known LE bytes and asserting the expected f64 bit patterns.
    ///
    /// Fixed literals catch a regression from `from_le_bytes` to `from_be_bytes` or
    /// `from_ne_bytes` more tightly than a `to_le_bytes` → `from_le_bytes` round-trip
    /// (which would be a tautology guaranteed by std on any host).
    #[test]
    fn decode_f64_slab_from_le_bytes_pins_chunks_exact_le_decode_algorithm() {
        // 1.0_f64:  bits = 0x3FF0_0000_0000_0000, LE bytes = [00 00 00 00 00 00 F0 3F]
        // -2.5_f64: bits = 0xC004_0000_0000_0000, LE bytes = [00 00 00 00 00 00 04 C0]
        let bytes: &[u8] = &[
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF0, 0x3F, // 1.0_f64
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0xC0, // -2.5_f64
        ];
        let decoded: Vec<f64> = decode_f64_slab_from_le_bytes(bytes).collect();
        assert_eq!(decoded.len(), 2);
        assert_eq!(
            decoded[0].to_bits(),
            1.0_f64.to_bits(),
            "1.0 fixture: LE bytes [00..F0 3F] must decode to 1.0, not from_be/ne_bytes"
        );
        assert_eq!(
            decoded[1].to_bits(),
            (-2.5_f64).to_bits(),
            "-2.5 fixture: LE bytes [00..04 C0] must decode to -2.5, not from_be/ne_bytes"
        );
    }

    /// Pins the LE on-disk contract for `read_f64_slab` — the public entry
    /// point — using explicit LE byte-literal fixtures.
    ///
    /// This is the entry-point counterpart to
    /// `decode_f64_slab_from_le_bytes_pins_chunks_exact_le_decode_algorithm`,
    /// which exercises the BE conversion kernel in isolation. On LE CI hosts
    /// `read_f64_slab` takes the zero-copy `spare_capacity_mut` + `set_len`
    /// fast path and never calls the kernel; the kernel test therefore does
    /// NOT cover that path. On BE hosts, this test exercises the kernel path
    /// again, providing a cross-host pin.
    ///
    /// Fixed literals (`[00..F0 3F]` → `1.0`, `[00..04 C0]` → `-2.5`) catch a
    /// `from_ne_bytes` / `from_be_bytes` regression more tightly than a
    /// `write_f64_slab` → `read_f64_slab` round-trip (which would be a
    /// tautology if both sides share the same bug).
    #[test]
    fn read_f64_slab_decodes_explicit_le_byte_fixture_pins_le_on_disk_contract() {
        // 1.0_f64:  bits = 0x3FF0_0000_0000_0000, LE bytes = [00 00 00 00 00 00 F0 3F]
        // -2.5_f64: bits = 0xC004_0000_0000_0000, LE bytes = [00 00 00 00 00 00 04 C0]
        let bytes: &[u8] = &[
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF0, 0x3F, // 1.0_f64
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0xC0, // -2.5_f64
        ];
        let decoded = read_f64_slab(&mut &bytes[..], 2).unwrap();
        assert_eq!(decoded.len(), 2);
        assert_eq!(
            decoded[0].to_bits(),
            0x3FF0_0000_0000_0000_u64,
            "1.0 fixture: LE bytes [00..F0 3F] must decode to 1.0, not from_be/ne_bytes"
        );
        assert_eq!(
            decoded[1].to_bits(),
            0xC004_0000_0000_0000_u64,
            "-2.5 fixture: LE bytes [00..04 C0] must decode to -2.5, not from_be/ne_bytes"
        );
    }

    #[test]
    fn check_len_rejects_len_above_max_naming_field_len_and_limit() {
        let just_above_limit = MAX_F64_ELEMENTS + 1;
        let err = check_len("ElasticResult.displacement", just_above_limit, MAX_F64_ELEMENTS)
            .expect_err("value above MAX_F64_ELEMENTS must be rejected");
        assert_eq!(
            err.kind(),
            io::ErrorKind::InvalidData,
            "expected InvalidData, got {err:?}"
        );
        let message = err.to_string();
        for expected in [
            "ElasticResult.displacement".to_string(),
            just_above_limit.to_string(),
            MAX_F64_ELEMENTS.to_string(),
        ] {
            assert!(
                message.contains(&expected),
                "message {message:?} must name {expected:?}"
            );
        }
    }

    #[test]
    fn check_len_accepts_len_up_to_max_and_honours_the_given_max() {
        assert_eq!(
            check_len("f", MAX_F64_ELEMENTS, MAX_F64_ELEMENTS).unwrap(),
            1 << 24
        );
        assert_eq!(check_len("f", 0, 7).unwrap(), 0);
        assert_eq!(check_len("f", 7, 7).unwrap(), 7);
        let err = check_len("f", 8, 7).expect_err("8 exceeds the given max of 7");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn severity_wire_discriminants_are_pinned() {
        let pinned = [
            (Severity::Info, 0u8),
            (Severity::Warning, 1),
            (Severity::Error, 2),
        ];
        for (severity, byte) in pinned {
            assert_eq!(severity_to_u8(severity), byte, "{severity:?} encodes");
            assert_eq!(severity_from_u8(byte).unwrap(), severity, "{byte} decodes");
        }
    }

    #[test]
    fn severity_from_u8_rejects_every_unknown_discriminant() {
        for b in 3..=u8::MAX {
            let err = severity_from_u8(b).expect_err("unknown discriminant must be rejected");
            assert_eq!(err.kind(), io::ErrorKind::InvalidData, "byte {b}");
        }
        let message = severity_from_u8(7).unwrap_err().to_string();
        assert!(message.contains('7'), "message {message:?} must name 7");
    }
}
