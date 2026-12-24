//! The on-disk cache's shared vocabulary, in two roles:
//!
//! - [`PersistentlyCacheable`], the opt-in trait for `ComputeNode` output
//!   value types that may be persisted across sessions. It lives in this leaf
//!   crate so each impl can sit beside its type (orphan rule) without a
//!   dependency cycle (task γ, #3834).
//! - The wire primitives every persisted codec shares: the header-length
//!   bound ([`MAX_SLAB_ELEMENTS`], [`check_len`]), the little-endian slab
//!   codec generic over its [`SlabElement`] ([`write_slab`], [`read_slab`])
//!   and the [`Severity`] byte ([`severity_to_u8`], [`severity_from_u8`]).
//!
//! # B1 invariant
//!
//! This file imports no `reify-*` crate: `bytemuck` is external and
//! [`Severity`] is this crate's own.

use std::io::{self, Read, Write};

use crate::diagnostics::Severity;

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

/// Upper bound on every header-declared slab length, in elements, checked
/// (via [`check_len`]) before the slab is allocated. A corrupted or tampered
/// cache entry could otherwise advertise a near-`u64::MAX` length and trigger
/// a multi-gigabyte reservation. `1 << 24` elements is 128 MiB of `f64` and
/// 384 MiB of `[f64; 3]` per slab: far above any plausible workstation-scale
/// solver or extraction output, yet small enough that a bound-passing claim
/// cannot weaponise the up-front reservation.
pub const MAX_SLAB_ELEMENTS: u64 = 1 << 24;

/// Validate a header-declared length against `max` and convert it to
/// `usize`. `field` is the caller's type-qualified label (for example
/// `"ElasticResult.displacement"`); it is named in the `InvalidData` error
/// so a rejected entry says which field was out of bounds.
pub fn check_len(field: &str, len: u64, max: u64) -> io::Result<usize> {
    if len > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{field} length {len} exceeds limit {max} (corrupted or tampered cache entry?)"
            ),
        ));
    }
    usize::try_from(len).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{field} length {len} does not fit in usize on this host"),
        )
    })
}

/// An element a persisted slab carries: plain old data with a fixed
/// little-endian wire form.
///
/// Implemented for `f64`, `u32` and `i32`, and for every array of a
/// `SlabElement` whose array type bytemuck accepts as `Pod` (`[u32; 3]`,
/// `[f64; 3]`, `[i32; 3]`, …). Without bytemuck's `min_const_generics`
/// feature, which this crate does not enable, bytemuck implements `Pod` only
/// for a listed set of array lengths; the `where` clause on the array impl
/// is what admits them.
///
/// On little-endian hosts [`write_slab`] and [`read_slab`] move the
/// in-memory bytes unchanged, so an element's wire form IS its native
/// little-endian memory layout. The two methods are the big-endian path and
/// must produce that same layout.
pub trait SlabElement: bytemuck::Pod {
    /// Decode one element from exactly `size_of::<Self>()` little-endian
    /// bytes.
    fn from_le_bytes(chunk: &[u8]) -> Self;

    /// Append this element's little-endian bytes to `out`.
    fn extend_le_bytes(&self, out: &mut Vec<u8>);
}

macro_rules! scalar_slab_element {
    ($($t:ty),*) => {$(
        impl SlabElement for $t {
            fn from_le_bytes(chunk: &[u8]) -> Self {
                <$t>::from_le_bytes(
                    chunk.try_into().expect("a slab chunk is exactly one element wide"),
                )
            }

            fn extend_le_bytes(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
        }
    )*};
}

scalar_slab_element!(f64, u32, i32);

impl<T: SlabElement, const N: usize> SlabElement for [T; N]
where
    [T; N]: bytemuck::Pod,
{
    fn from_le_bytes(chunk: &[u8]) -> Self {
        let width = std::mem::size_of::<T>();
        std::array::from_fn(|i| T::from_le_bytes(&chunk[i * width..(i + 1) * width]))
    }

    fn extend_le_bytes(&self, out: &mut Vec<u8>) {
        for component in self {
            component.extend_le_bytes(out);
        }
    }
}

/// Write a slice of [`SlabElement`]s to `w` in unconditionally little-endian
/// byte order.
///
/// On little-endian hosts (the common case) the native bytes are already
/// little-endian, so `bytemuck::cast_slice::<T, u8>` reinterprets the `&[T]`
/// buffer as `&[u8]` without any copy — a zero-copy fast path. On big-endian
/// hosts a temporary `Vec<u8>` is built through
/// [`SlabElement::extend_le_bytes`] (per-component CPU byte-swap, single bulk
/// `write_all` to `w`). The BE path uses `try_reserve_exact` for OOM-safe
/// sizing; overflow of the byte count is impossible because the slice already
/// exists in memory, so `size_of_val(slab)` is by construction representable
/// in `usize`.
///
/// Empty input produces zero bytes on disk. The on-disk format is
/// unconditionally little-endian regardless of host byte order.
pub fn write_slab<T: SlabElement>(w: &mut impl Write, slab: &[T]) -> io::Result<()> {
    #[cfg(target_endian = "little")]
    {
        w.write_all(bytemuck::cast_slice::<T, u8>(slab))
    }
    #[cfg(target_endian = "big")]
    {
        let mut buf: Vec<u8> = Vec::new();
        buf.try_reserve_exact(std::mem::size_of_val(slab))
            .map_err(io::Error::other)?;
        for v in slab {
            v.extend_le_bytes(&mut buf);
        }
        w.write_all(&buf)
    }
}

/// Read `len` little-endian [`SlabElement`]s from `r` and return them as a
/// freshly allocated `Vec<T>`.
///
/// The caller is responsible for validating `len` against
/// [`MAX_SLAB_ELEMENTS`] (via [`check_len`]) before calling this function;
/// `len: usize` arrives pre-validated so no field-name parameter is needed
/// here.
///
/// On little-endian hosts `read_exact` fills the `Vec<T>` backing store
/// directly in a single call via `spare_capacity_mut` — no intermediate byte
/// buffer and no zero-initialisation pass. `set_len` is called only after
/// `read_exact` returns `Ok`, keeping the `unsafe` scope as narrow as
/// possible. On big-endian hosts a temporary `Vec<u8>` byte buffer is
/// allocated, filled via `read_exact`, then decoded by
/// `decode_slab_from_le_bytes`.
///
/// `try_reserve_exact` surfaces allocation failure as `io::Error` rather than
/// aborting via `Vec::with_capacity`'s panic-on-OOM path. `checked_mul` on the
/// byte sizing guards against a future increase to [`MAX_SLAB_ELEMENTS`]
/// silently overflowing the byte count.
///
/// `read_exact` returns `Err(UnexpectedEof)` on a short slab; the `?`
/// propagates before `set_len` is reached, so no partially-initialised `Vec`
/// is ever observed.
pub fn read_slab<T: SlabElement>(r: &mut impl Read, len: usize) -> io::Result<Vec<T>> {
    let bytes = len
        .checked_mul(std::mem::size_of::<T>())
        .ok_or_else(|| io::Error::other("slab byte size overflows usize"))?;
    let mut vec: Vec<T> = Vec::new();
    vec.try_reserve_exact(len).map_err(io::Error::other)?;
    #[cfg(target_endian = "little")]
    {
        // Fill via spare_capacity_mut so that set_len is only called after
        // read_exact succeeds. This avoids materialising &mut [T] to
        // uninitialised memory: spare_capacity_mut() yields
        // &mut [MaybeUninit<T>], which is always legal to hold regardless of
        // the underlying bytes' state.
        let spare = vec.spare_capacity_mut(); // &mut [MaybeUninit<T>], len >= len
        // SAFETY: MaybeUninit<T> has the size of T and no stricter alignment
        // requirement than u8 can meet. from_raw_parts_mut over
        // `bytes = len * size_of::<T>()` bytes covers exactly the first `len`
        // MaybeUninit<T> slots, which exist because capacity >= len after the
        // successful try_reserve_exact. Materialising &mut [u8] to
        // uninitialised bytes is sound because u8 has no validity invariants;
        // read_exact overwrites every byte before any is read.
        let byte_slice: &mut [u8] =
            unsafe { std::slice::from_raw_parts_mut(spare.as_mut_ptr().cast::<u8>(), bytes) };
        r.read_exact(byte_slice)?;
        // SAFETY: (a) capacity >= len after the successful try_reserve_exact
        // above; (b) all `bytes` bytes are now initialised — read_exact
        // returned Ok(()), so every byte of the first `len` slots was written;
        // (c) T: SlabElement implies bytemuck::Pod, so any bit pattern is a
        // valid T. set_len is only reached on the Ok path, so no
        // partially-uninitialised Vec exists.
        unsafe {
            vec.set_len(len);
        }
    }
    #[cfg(target_endian = "big")]
    {
        let mut byte_buf: Vec<u8> = Vec::new();
        byte_buf
            .try_reserve_exact(bytes)
            .map_err(io::Error::other)?;
        byte_buf.resize(bytes, 0u8);
        r.read_exact(&mut byte_buf)?;
        vec.extend(decode_slab_from_le_bytes::<T>(&byte_buf));
    }
    Ok(vec)
}

/// Conversion-only kernel of the BE `read_slab` branch: a lazy
/// `chunks_exact(size_of::<T>()) → T::from_le_bytes` decode, so
/// `vec.extend(...)` pushes each value straight into the pre-reserved output.
///
/// It is a separate function so the BE algorithm can be pinned by the
/// `decode_slab_from_le_bytes_pins_*` tests on every host; the BE branch
/// itself is unreachable on LE hosts. The LE branch does not call it, since it
/// reads straight into `spare_capacity_mut`.
///
/// **Alignment contract:** `bytes.len()` must be a multiple of
/// `size_of::<T>()`. A `debug_assert_eq!` enforces this in debug builds; in
/// release builds `chunks_exact` silently ignores any trailing bytes.
/// `read_slab` always passes `len * size_of::<T>()` bytes.
#[cfg(any(test, target_endian = "big"))]
fn decode_slab_from_le_bytes<T: SlabElement>(bytes: &[u8]) -> impl Iterator<Item = T> + '_ {
    let width = std::mem::size_of::<T>();
    debug_assert_eq!(
        bytes.len() % width,
        0,
        "decode_slab_from_le_bytes requires an input length that is a multiple of the \
         {width}-byte element; got {} bytes (trailing bytes are silently ignored by \
         chunks_exact)",
        bytes.len()
    );
    bytes.chunks_exact(width).map(T::from_le_bytes)
}

/// Encode a [`Severity`] as its on-disk byte. These discriminants are the wire
/// contract of every persisted diagnostic; pinned by
/// `severity_wire_discriminants_are_pinned`.
pub fn severity_to_u8(s: Severity) -> u8 {
    match s {
        Severity::Info => 0,
        Severity::Warning => 1,
        Severity::Error => 2,
    }
}

/// Decode an on-disk [`Severity`] byte, rejecting an unknown value with
/// `InvalidData` so a corrupt or tampered entry surfaces as a cache miss
/// rather than as a silently wrong severity. `field` is the caller's
/// type-qualified label (for example `"PersistedDiagnostic.severity"`), named
/// in the error as [`check_len`] names its own.
pub fn severity_from_u8(field: &str, b: u8) -> io::Result<Severity> {
    match b {
        0 => Ok(Severity::Info),
        1 => Ok(Severity::Warning),
        2 => Ok(Severity::Error),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{field} unknown Severity discriminant {b} (corrupted or tampered cache entry?)"
            ),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::Severity;

    /// Direct round-trip test for the generic `write_slab` / `read_slab` pair
    /// at `f64`, independent of any zstd/bincode wrapper. The slab contains
    /// values whose byte patterns expose any LE-vs-native-endian bug AND any
    /// uninitialised-byte leak: a bit-scrambled integer, NaN, ±∞, and ±0.
    #[test]
    fn write_slab_then_read_slab_round_trips_f64_bit_patterns_directly() {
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
        write_slab(&mut buf, &slab).unwrap();
        // Buffer length must equal slab.len() * 8 bytes.
        assert_eq!(buf.len(), slab.len() * 8);
        // First 8 bytes must equal `1.0_f64.to_le_bytes()` — pins LE on-disk
        // byte order independent of host endianness.
        assert_eq!(&buf[..8], &1.0_f64.to_le_bytes());
        // Read back and compare bit patterns (NaN-safe: to_bits() compares raw
        // 64-bit values, so signaling-NaN payloads, signed zeros, etc. are
        // preserved exactly).
        let decoded = read_slab::<f64>(&mut &buf[..], slab.len()).unwrap();
        assert_eq!(decoded.len(), slab.len());
        for (d, o) in decoded.iter().zip(slab.iter()) {
            assert_eq!(d.to_bits(), o.to_bits(), "bit pattern drift");
        }
    }

    /// Write `slab`, check it occupies exactly its in-memory byte size, read
    /// it back, and require equal values.
    fn assert_round_trips<T: SlabElement + PartialEq + std::fmt::Debug>(slab: &[T]) {
        let mut buf: Vec<u8> = Vec::new();
        write_slab(&mut buf, slab).unwrap();
        assert_eq!(buf.len(), std::mem::size_of_val(slab), "{slab:?}");
        let decoded = read_slab::<T>(&mut &buf[..], slab.len()).unwrap();
        assert_eq!(decoded, slab);
    }

    /// Every element type a persisted codec writes round-trips through the
    /// one generic pair, the empty slab included.
    #[test]
    fn write_slab_then_read_slab_round_trips_every_element_type() {
        assert_round_trips::<f64>(&[1.0, -2.5, 1e300]);
        assert_round_trips::<u32>(&[0, 1, u32::MAX, 0xDEAD_BEEF]);
        assert_round_trips::<[u32; 3]>(&[[0, 1, 2], [u32::MAX, 7, 0xCAFE_BABE]]);
        assert_round_trips::<[f64; 3]>(&[[1.0, -0.5, 3.25], [-1e-300, 0.0, 2.0]]);
        assert_round_trips::<[i32; 3]>(&[[-1, 0, 1], [i32::MIN, i32::MAX, -7]]);

        assert_round_trips::<f64>(&[]);
        assert_round_trips::<u32>(&[]);
        assert_round_trips::<[u32; 3]>(&[]);
        assert_round_trips::<[f64; 3]>(&[]);
        assert_round_trips::<[i32; 3]>(&[]);
    }

    /// The on-disk layout is little-endian on every host, element by element
    /// and component by component.
    #[test]
    fn write_slab_pins_the_little_endian_byte_layout() {
        let mut buf: Vec<u8> = Vec::new();
        write_slab(&mut buf, &[[1u32, 2, 3]]).unwrap();
        assert_eq!(buf, [1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]);

        let mut buf: Vec<u8> = Vec::new();
        write_slab(&mut buf, &[[-1i32, 0, 1]]).unwrap();
        assert_eq!(buf, [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 1, 0, 0, 0]);

        let mut buf: Vec<u8> = Vec::new();
        write_slab(&mut buf, &[1.0f64]).unwrap();
        assert_eq!(buf, 1.0f64.to_le_bytes());
    }

    /// Pins that `read_slab` fails loudly with `UnexpectedEof` on short input
    /// rather than reaching the unsafe `set_len` call, for every element
    /// type. The post-condition this test verifies is that `set_len` is gated
    /// on `read_exact`'s Ok path — no partially-initialised `Vec` is ever
    /// exposed to the caller on a short read.
    #[test]
    fn read_slab_returns_unexpected_eof_on_short_input_for_every_element_type() {
        // 7 bytes: short of one element of every type below. Requesting 4
        // elements makes the fault occur at the very first element boundary.
        let short = [0u8; 7];
        let kinds = [
            read_slab::<f64>(&mut &short[..], 4).map(drop),
            read_slab::<u32>(&mut &short[..], 4).map(drop),
            read_slab::<[u32; 3]>(&mut &short[..], 4).map(drop),
            read_slab::<[f64; 3]>(&mut &short[..], 4).map(drop),
            read_slab::<[i32; 3]>(&mut &short[..], 4).map(drop),
        ];
        for (i, result) in kinds.into_iter().enumerate() {
            let err = result.expect_err("short input must return Err");
            assert_eq!(
                err.kind(),
                io::ErrorKind::UnexpectedEof,
                "element type #{i}: expected UnexpectedEof, got {err:?}"
            );
        }
    }

    /// Pins the BE `chunks_exact(size_of::<T>()) → T::from_le_bytes` algorithm
    /// host-agnostically via a fixed byte-literal fixture. The BE branch of
    /// `read_slab` is `#[cfg(target_endian = "big")]`-gated and unreachable on
    /// LE CI hosts — this test exercises the conversion-only logic on any host
    /// by calling the kernel directly with known LE bytes and asserting the
    /// expected f64 bit patterns.
    ///
    /// Fixed literals catch a regression from `from_le_bytes` to `from_be_bytes` or
    /// `from_ne_bytes` more tightly than a `to_le_bytes` → `from_le_bytes` round-trip
    /// (which would be a tautology guaranteed by std on any host).
    #[test]
    fn decode_slab_from_le_bytes_pins_the_f64_le_decode_algorithm() {
        // 1.0_f64:  bits = 0x3FF0_0000_0000_0000, LE bytes = [00 00 00 00 00 00 F0 3F]
        // -2.5_f64: bits = 0xC004_0000_0000_0000, LE bytes = [00 00 00 00 00 00 04 C0]
        let bytes: &[u8] = &[
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF0, 0x3F, // 1.0_f64
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0xC0, // -2.5_f64
        ];
        let decoded: Vec<f64> = decode_slab_from_le_bytes::<f64>(bytes).collect();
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

    /// The same BE kernel over an array element: 12-byte chunks, each split
    /// into three little-endian `i32` components in order.
    #[test]
    fn decode_slab_from_le_bytes_pins_the_i32x3_le_decode_algorithm() {
        let bytes: &[u8] = &[
            // [-1, 0, 1]
            0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
            // [MIN, MAX, 258]
            0x00, 0x00, 0x00, 0x80, 0xff, 0xff, 0xff, 0x7f, 0x02, 0x01, 0x00, 0x00,
        ];
        let decoded: Vec<[i32; 3]> = decode_slab_from_le_bytes::<[i32; 3]>(bytes).collect();
        assert_eq!(decoded, [[-1, 0, 1], [i32::MIN, i32::MAX, 258]]);
    }

    /// Pins the LE on-disk contract for `read_slab` — the public entry
    /// point — using explicit LE byte-literal fixtures.
    ///
    /// This is the entry-point counterpart to the decode-kernel tests above,
    /// which exercise the BE conversion kernel in isolation. On LE CI hosts
    /// `read_slab` takes the zero-copy `spare_capacity_mut` + `set_len`
    /// fast path and never calls the kernel; the kernel tests therefore do
    /// NOT cover that path. On BE hosts, this test exercises the kernel path
    /// again, providing a cross-host pin.
    ///
    /// Fixed literals (`[00..F0 3F]` → `1.0`, `[00..04 C0]` → `-2.5`) catch a
    /// `from_ne_bytes` / `from_be_bytes` regression more tightly than a
    /// `write_slab` → `read_slab` round-trip (which would be a
    /// tautology if both sides share the same bug).
    #[test]
    fn read_slab_decodes_explicit_le_byte_fixture_pins_le_on_disk_contract() {
        // 1.0_f64:  bits = 0x3FF0_0000_0000_0000, LE bytes = [00 00 00 00 00 00 F0 3F]
        // -2.5_f64: bits = 0xC004_0000_0000_0000, LE bytes = [00 00 00 00 00 00 04 C0]
        let bytes: &[u8] = &[
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF0, 0x3F, // 1.0_f64
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0xC0, // -2.5_f64
        ];
        let decoded = read_slab::<f64>(&mut &bytes[..], 2).unwrap();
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
        let just_above_limit = MAX_SLAB_ELEMENTS + 1;
        let err = check_len(
            "ElasticResult.displacement",
            just_above_limit,
            MAX_SLAB_ELEMENTS,
        )
        .expect_err("value above MAX_SLAB_ELEMENTS must be rejected");
        assert_eq!(
            err.kind(),
            io::ErrorKind::InvalidData,
            "expected InvalidData, got {err:?}"
        );
        let message = err.to_string();
        for expected in [
            "ElasticResult.displacement".to_string(),
            just_above_limit.to_string(),
            MAX_SLAB_ELEMENTS.to_string(),
        ] {
            assert!(
                message.contains(&expected),
                "message {message:?} must name {expected:?}"
            );
        }
    }

    /// The one slab cap rejects a header-declared length one past it, naming
    /// the caller's field label.
    #[test]
    fn check_len_rejects_one_past_the_slab_cap_naming_the_field() {
        let err = check_len("X.y", MAX_SLAB_ELEMENTS + 1, MAX_SLAB_ELEMENTS)
            .expect_err("one past MAX_SLAB_ELEMENTS must be rejected");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData, "{err:?}");
        assert!(err.to_string().contains("X.y"), "{err}");
    }

    #[test]
    fn check_len_accepts_len_up_to_max_and_honours_the_given_max() {
        assert_eq!(
            check_len("f", MAX_SLAB_ELEMENTS, MAX_SLAB_ELEMENTS).unwrap(),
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
            assert_eq!(
                severity_from_u8("T.severity", byte).unwrap(),
                severity,
                "{byte} decodes"
            );
        }
    }

    #[test]
    fn severity_from_u8_rejects_every_unknown_discriminant_naming_the_field() {
        for b in 3..=u8::MAX {
            let err = severity_from_u8("T.severity", b)
                .expect_err("unknown discriminant must be rejected");
            assert_eq!(err.kind(), io::ErrorKind::InvalidData, "byte {b}");
        }
        let message = severity_from_u8("Outer.diagnostics.severity", 7)
            .unwrap_err()
            .to_string();
        assert!(
            message.starts_with("Outer.diagnostics.severity unknown Severity discriminant 7"),
            "message {message:?} must name the field and the byte"
        );
    }
}
