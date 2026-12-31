//! `Value`'s equality, total order and content hash: one contract, `a == b` ⇔ `a.cmp(&b) == Equal` ⇒ equal `content_hash`, with every float told apart by its bits and every NaN the one canonical NaN (`crate::float_identity`); the hash follows `==` bar the printed forms `content_hash`'s doc names, and the order, too, reads a `Field`'s types by their printed form where `==` compares them as types.

use reify_core::ElementKey;
use reify_core::hash::ContentHash;
use reify_core::identity::ValueCellId;
use reify_core::ty::Type;

use crate::float_identity;

use super::value_type::{Value, ValueMap, normalize_range_flags, user_fields};

// ── Float ordering strategy ───────────────────────────────────────────────────
//
// `f64::to_bits().cmp()` and `f64::total_cmp()` produce *different* total orders:
//
//   to_bits().cmp()  — treats the f64 bit pattern as a u64. The sign bit is the
//     MSB, so all negative floats (including -0.0) sort *above* all positive
//     values. Among negatives, larger magnitude → larger exponent → larger u64,
//     so more-negative values sort *higher*, not lower. NaN canonical bits
//     (0x7FF8_0000_0000_0000) sort after +Infinity (0x7FF0_0000_0000_0000).
//
//   total_cmp()      — implements IEEE 754 totalOrder. Negative floats sort
//     *below* positive values. -0.0 sorts just below +0.0. NaN still sorts
//     after +Infinity. This matches mathematical intuition.
//
// `Value::Real`, `Value::Scalar`, `Value::Complex`, `Value::Orientation` and
// `Value::AffineMap` order their floats by `float_identity::order`, which is
// `total_cmp()` over the canonical floats: every NaN is the one canonical NaN
// (`float_identity::CANONICAL_NAN_BITS`) and sorts after +Infinity (see
// `impl Ord for Value`).
//
// Migration note: any persisted or long-lived `BTreeSet<Value>` or
// `BTreeMap<Value, _>` containing NaN or negative-float keys created under the
// old `to_bits()` ordering would have stale tree invariants and must be fully
// rebuilt before use.
// ─────────────────────────────────────────────────────────────────────────────

impl Value {
    /// The key this value stands at as an element of a set in a call chain:
    /// its `content_hash`, a function of the value alone and the same in
    /// every run, which tells two members of one set apart as far as that
    /// hash does. The one place the key is made.
    pub fn element_key(&self) -> ElementKey {
        ElementKey::new(self.content_hash().0)
    }

    /// The value's content hash: a function of the value alone and the same
    /// in every run, which follows `==`. Every float is hashed by its bits,
    /// every NaN being the canonical NaN (`crate::float_identity`), so two
    /// values `==` holds for hash alike, and `-0.0` and `+0.0` hash apart, as
    /// `==` tells them apart.
    ///
    /// It tells apart two values `==` tells apart, bar a 128-bit collision
    /// and two printed forms that are not one to one, where `==` compares what
    /// they print: a `Field`'s types, which a structure, a type parameter and a
    /// trait object of one name print alike, and a lambda's parameter and
    /// capture cells, which print as `entity.member` and so alike for two
    /// cells whose names hold a `.`.
    pub fn content_hash(&self) -> ContentHash {
        // Content-hash tag registry (first byte of every ContentHash payload):
        // 0=Bool, 1=Int, 2=Real, 3=String, 4=Scalar, 5=Undef, 6=Enum, 7=List,
        // 8=Set, 9=Map, 10=Satisfaction(reserved), 11=Option, 12=Lambda, 13=Field,
        // 14=Tensor, 15=Complex, 16=Orientation, 17=Range, 18=Point, 19=Vector,
        // 20=Frame, 21=Transform, 22=Plane, 23=Axis, 24=BoundingBox, 25=Matrix,
        // 26=SampledField, 27=StructureInstance, 28=GeometryHandle, 29=AffineMap,
        // 30=Selector (task 4116 / α), 31=Feature, 32=Geometry (geometry-on-the-core β)
        match self {
            Value::Bool(b) => ContentHash::of(&[0, *b as u8]),
            Value::Int(i) => {
                let mut buf = [0u8; 9];
                buf[0] = 1;
                buf[1..].copy_from_slice(&i.to_le_bytes());
                ContentHash::of(&buf)
            }
            Value::Real(r) => {
                let mut buf = [0u8; 9];
                buf[0] = 2;
                let bits = float_identity::bits(*r);
                buf[1..].copy_from_slice(&bits.to_le_bytes());
                ContentHash::of(&buf)
            }
            Value::String(s) => ContentHash::of(&[3]).combine(ContentHash::of_str(s)),
            Value::Scalar {
                si_value,
                dimension,
            } => {
                let bits = float_identity::bits(*si_value);
                let mut buf = [0u8; 9];
                buf[0] = 4;
                buf[1..].copy_from_slice(&bits.to_le_bytes());
                ContentHash::of(&buf).combine(dimension.content_hash())
            }
            // tag=6; INV-5: bare-enum hash = of(&[6])+of_str(type)+of_str(variant)
            // with NO length and NO payload bytes for EMPTY payloads (preserves
            // bit-for-bit bare-enum hash — S5 pins this).  Non-empty payloads
            // fold fields sorted by name (mirrors the Value::StructureInstance arm
            // below), giving construction-order-independent hashing.
            Value::Enum { type_name, variant, payload } => {
                let mut h = ContentHash::of(&[6])
                    .combine(ContentHash::of_str(type_name))
                    .combine(ContentHash::of_str(variant));
                if !payload.is_empty() {
                    let mut entries: Vec<(&String, &Value)> =
                        payload.iter().map(|(k, v)| (k, v)).collect();
                    entries.sort_by(|a, b| a.0.cmp(b.0));
                    h = h.combine(ContentHash::of(&(entries.len() as u64).to_le_bytes()));
                    for (name, val) in entries {
                        h = h.combine(ContentHash::of_str(name));
                        h = h.combine(val.content_hash());
                    }
                }
                h
            }
            Value::List(items) => {
                let mut h = ContentHash::of(&[7]);
                h = h.combine(ContentHash::of(&(items.len() as u64).to_le_bytes()));
                for item in items {
                    h = h.combine(item.content_hash());
                }
                h
            }
            Value::Set(items) => {
                let mut h = ContentHash::of(&[8]);
                h = h.combine(ContentHash::of(&(items.len() as u64).to_le_bytes()));
                for item in items {
                    h = h.combine(item.content_hash());
                }
                h
            }
            Value::Map(entries) => {
                let mut h = ContentHash::of(&[9]);
                h = h.combine(ContentHash::of(&(entries.len() as u64).to_le_bytes()));
                for (k, v) in entries {
                    h = h.combine(k.content_hash()).combine(v.content_hash());
                }
                h
            }
            Value::Option(inner) => match inner {
                // Tag [11] — tag [10] is exclusively reserved for Satisfaction
                None => ContentHash::of(&[11, 0]),
                Some(v) => ContentHash::of(&[11, 1]).combine(v.content_hash()),
            },
            Value::Field {
                domain_type,
                codomain_type,
                source,
                lambda,
            } => {
                let mut h = ContentHash::of(&[13]);
                h = h.combine(domain_type.content_hash());
                h = h.combine(codomain_type.content_hash());
                h = h.combine(ContentHash::of_str(&format!("{:?}", source)));
                h = h.combine(lambda.content_hash());
                h
            }
            Value::Lambda {
                params,
                body,
                captures,
            } => {
                let mut h = ContentHash::of(&[12]);
                h = h.combine(ContentHash::of(&(params.len() as u64).to_le_bytes()));
                for (name, id) in params {
                    h = h.combine(ContentHash::of_str(name));
                    h = h.combine(ContentHash::of_str(&format!("{}", id)));
                }
                h = h.combine(body.content_hash);
                for (id, val) in sorted_captures(captures) {
                    h = h.combine(ContentHash::of_str(&format!("{}", id)));
                    h = h.combine(val.content_hash());
                }
                h
            }
            Value::Tensor(items) => {
                let mut h = ContentHash::of(&[14]);
                h = h.combine(ContentHash::of(&(items.len() as u64).to_le_bytes()));
                for item in items {
                    h = h.combine(item.content_hash());
                }
                h
            }
            Value::Point(items) => {
                let mut h = ContentHash::of(&[18]);
                h = h.combine(ContentHash::of(&(items.len() as u64).to_le_bytes()));
                for item in items {
                    h = h.combine(item.content_hash());
                }
                h
            }
            Value::Vector(items) => {
                let mut h = ContentHash::of(&[19]);
                h = h.combine(ContentHash::of(&(items.len() as u64).to_le_bytes()));
                for item in items {
                    h = h.combine(item.content_hash());
                }
                h
            }
            Value::Complex { re, im, dimension } => {
                // tag=15; combine with dimension hash
                let re_bits = float_identity::bits(*re);
                let im_bits = float_identity::bits(*im);
                let mut buf = [0u8; 17];
                buf[0] = 15;
                buf[1..9].copy_from_slice(&re_bits.to_le_bytes());
                buf[9..17].copy_from_slice(&im_bits.to_le_bytes());
                ContentHash::of(&buf).combine(dimension.content_hash())
            }
            Value::Orientation { w, x, y, z } => {
                // tag=16
                let canon = |v: &f64| float_identity::bits(*v);
                let mut buf = [0u8; 33];
                buf[0] = 16;
                buf[1..9].copy_from_slice(&canon(w).to_le_bytes());
                buf[9..17].copy_from_slice(&canon(x).to_le_bytes());
                buf[17..25].copy_from_slice(&canon(y).to_le_bytes());
                buf[25..33].copy_from_slice(&canon(z).to_le_bytes());
                ContentHash::of(&buf)
            }
            Value::Frame { origin, basis } => {
                // tag=20; combine origin and basis content hashes
                ContentHash::of(&[20])
                    .combine(origin.content_hash())
                    .combine(basis.content_hash())
            }
            Value::Transform {
                rotation,
                translation,
            } => {
                // tag=21; combine rotation and translation content hashes
                ContentHash::of(&[21])
                    .combine(rotation.content_hash())
                    .combine(translation.content_hash())
            }
            Value::Plane { origin, normal } => {
                // tag=22; combine origin and normal content hashes
                ContentHash::of(&[22])
                    .combine(origin.content_hash())
                    .combine(normal.content_hash())
            }
            Value::Axis { origin, direction } => {
                // tag=23; combine origin and direction content hashes
                ContentHash::of(&[23])
                    .combine(origin.content_hash())
                    .combine(direction.content_hash())
            }
            Value::Direction(u) => {
                // tag=30; UnitVec3 holds no NaN, so plain bits suffice.
                let [x, y, z] = u.components();
                let mut buf = [0u8; 25];
                buf[0] = 30;
                buf[1..9].copy_from_slice(&x.to_bits().to_le_bytes());
                buf[9..17].copy_from_slice(&y.to_bits().to_le_bytes());
                buf[17..25].copy_from_slice(&z.to_bits().to_le_bytes());
                ContentHash::of(&buf)
            }
            Value::BoundingBox { min, max } => {
                // tag=24; combine min and max content hashes
                ContentHash::of(&[24])
                    .combine(min.content_hash())
                    .combine(max.content_hash())
            }
            Value::Range {
                lower,
                upper,
                lower_inclusive,
                upper_inclusive,
            } => {
                // Defensive re-normalization: None bounds → inclusive=false
                let (lower_inclusive, upper_inclusive) =
                    normalize_range_flags(lower, upper, *lower_inclusive, *upper_inclusive);
                // tag=17; flags then optional bounds
                let mut h = ContentHash::of(&[17, lower_inclusive as u8, upper_inclusive as u8]);
                match lower {
                    None => h = h.combine(ContentHash::of(&[0])),
                    Some(v) => h = h.combine(ContentHash::of(&[1])).combine(v.content_hash()),
                }
                match upper {
                    None => h = h.combine(ContentHash::of(&[0])),
                    Some(v) => h = h.combine(ContentHash::of(&[1])).combine(v.content_hash()),
                }
                h
            }
            Value::Matrix(rows) => {
                // tag=25; hash row count, then per-row col count + element hashes
                let mut h = ContentHash::of(&[25]);
                h = h.combine(ContentHash::of(&(rows.len() as u64).to_le_bytes()));
                for row in rows {
                    h = h.combine(ContentHash::of(&(row.len() as u64).to_le_bytes()));
                    for elem in row {
                        h = h.combine(elem.content_hash());
                    }
                }
                h
            }
            Value::SampledField(sf) => {
                // tag=26; combine name + kind + bounds + spacing + interpolation + data.
                // oob_emitted is intentionally excluded — it's a runtime-mutability
                // slot, not semantic content (see SampledField doc).
                let mut h = ContentHash::of(&[26]);
                h = h.combine(ContentHash::of(sf.name.as_bytes()));
                h = h.combine(ContentHash::of(format!("{:?}", sf.kind).as_bytes()));
                let hash_floats = |slice: &[f64]| -> ContentHash {
                    let mut hh = ContentHash::of(&(slice.len() as u64).to_le_bytes());
                    for f in slice {
                        hh = hh.combine(ContentHash::of(&float_identity::bits(*f).to_le_bytes()));
                    }
                    hh
                };
                h = h.combine(hash_floats(&sf.bounds_min));
                h = h.combine(hash_floats(&sf.bounds_max));
                h = h.combine(hash_floats(&sf.spacing));
                h = h.combine(ContentHash::of(&(sf.axis_grids.len() as u64).to_le_bytes()));
                for grid in &sf.axis_grids {
                    h = h.combine(hash_floats(grid));
                }
                h = h.combine(ContentHash::of(
                    format!("{:?}", sf.interpolation).as_bytes(),
                ));
                h = h.combine(hash_floats(&sf.data));
                h
            }
            Value::StructureInstance(data) => {
                // tag=27; cross-Engine-stable identity: name + version + the
                // sorted-by-key field hashes. `type_id` is intentionally
                // excluded — it is a per-Engine ephemeral handle, while the
                // persistent cache key must survive Engine restarts (PRD §5).
                // The `@@materialized_annotations` overlay key is excluded so
                // attaching the overlay never perturbs the persistent cache key.
                let mut h = ContentHash::of(&[27]);
                h = h.combine(ContentHash::of_str(&data.type_name));
                h = h.combine(ContentHash::of(&data.version.to_le_bytes()));
                let mut entries: Vec<(&String, &Value)> = user_fields(data).collect();
                entries.sort_by(|a, b| a.0.cmp(b.0));
                h = h.combine(ContentHash::of(&(entries.len() as u64).to_le_bytes()));
                for (k, v) in entries {
                    h = h.combine(ContentHash::of_str(k));
                    h = h.combine(v.content_hash());
                }
                h
            }
            Value::GeometryHandle {
                realization_ref,
                upstream_values_hash,
                ..
            } => {
                // tag=28; cross-Engine-stable identity: realization entity +
                // index + upstream_values_hash. `kernel_handle` is intentionally
                // excluded — it is an ephemeral session-scoped id (GHR-β §DD).
                ContentHash::of(&[28])
                    .combine(ContentHash::of_str(&realization_ref.entity))
                    .combine(ContentHash::of(&realization_ref.index.to_le_bytes()))
                    .combine(ContentHash::of(upstream_values_hash))
            }
            Value::AffineMap { linear, translation } => {
                // tag=29; 97-byte buffer: 1 tag + 9×8 linear (row-major) + 3×8 translation.
                let mut buf = [0u8; 97];
                buf[0] = 29;
                let mut offset = 1usize;
                for row in linear.iter() {
                    for &v in row.iter() {
                        let bits = float_identity::bits(v);
                        buf[offset..offset + 8].copy_from_slice(&bits.to_le_bytes());
                        offset += 8;
                    }
                }
                for &v in translation.iter() {
                    let bits = float_identity::bits(v);
                    buf[offset..offset + 8].copy_from_slice(&bits.to_le_bytes());
                    offset += 8;
                }
                ContentHash::of(&buf)
            }
            // tag=30; Selector equality IS this hash.
            Value::Selector(sv) => sv.content_hash(),
            // tag=31: next free after Selector=30; content_hash_bytes is the frozen FeatureId encoding
            Value::Feature(fid) => ContentHash::of(&[31]).combine(ContentHash::of(&fid.content_hash_bytes())),
            // tag=32; a description's equality IS its content (which folds each
            // input's content hash).
            Value::Geometry(description) => ContentHash::of(&[32]).combine(description.content()),
            Value::Undef => ContentHash::of(&[5]),
        }
    }
}

/// A `Field`'s domain or codomain as the order reads it: the rendering
/// `Type::content_hash` folds, so two modules' same-named enums are told apart.
fn qualified(ty: &Type) -> String {
    ty.qualified().to_string()
}

/// Sort captures by ValueCellId for deterministic comparison/hashing.
fn sorted_captures(captures: &ValueMap) -> Vec<(&ValueCellId, &Value)> {
    let mut caps: Vec<_> = captures.iter().collect();
    caps.sort_by_key(|(id, _)| *id);
    caps
}

/// Bit-identity equality for `Value`.
///
/// Float-bearing variants (`Real`, `Scalar`, `Complex`, `Orientation`,
/// `AffineMap`) compare their floats by `float_identity::same`: by bits, every
/// NaN being the canonical NaN. So `-0.0 != +0.0`, and any NaN equals any
/// other NaN, whatever its payload or sign.
///
/// **Eq/Ord/hash contract:** this impl and `impl Ord for Value` define one
/// equality, `a == b` iff `a.cmp(&b) == Ordering::Equal`, and `a == b`
/// implies `a.content_hash() == b.content_hash()`. Any change to one of the
/// three must keep the others in step.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Real(a), Value::Real(b)) => float_identity::same(*a, *b),
            (Value::String(a), Value::String(b)) => a == b,
            (
                Value::Scalar {
                    si_value: a,
                    dimension: ad,
                },
                Value::Scalar {
                    si_value: b,
                    dimension: bd,
                },
            ) => float_identity::same(*a, *b) && ad == bd,
            (
                Value::Enum {
                    type_name: a,
                    variant: av,
                    payload: ap,
                },
                Value::Enum {
                    type_name: b,
                    variant: bv,
                    payload: bp,
                },
            ) => {
                if a != b || av != bv {
                    false
                } else {
                    // Payload comparison is field-order-independent: sort both
                    // by field name, then compare element-wise.  Mirrors the
                    // StructureInstance arm of `impl Ord for Value`.
                    let mut ae: Vec<(&String, &Value)> = ap.iter().map(|(k, v)| (k, v)).collect();
                    ae.sort_by(|x, y| x.0.cmp(y.0));
                    let mut be: Vec<(&String, &Value)> = bp.iter().map(|(k, v)| (k, v)).collect();
                    be.sort_by(|x, y| x.0.cmp(y.0));
                    ae == be
                }
            }
            (Value::List(a), Value::List(b)) => a == b,
            (Value::Tensor(a), Value::Tensor(b)) => a == b,
            (Value::Point(a), Value::Point(b)) => a == b,
            (Value::Vector(a), Value::Vector(b)) => a == b,
            (Value::Set(a), Value::Set(b)) => a == b,
            (Value::Map(a), Value::Map(b)) => a == b,
            (Value::Option(a), Value::Option(b)) => a == b,
            (
                Value::Field {
                    domain_type: ad,
                    codomain_type: ac,
                    source: as_,
                    lambda: al,
                },
                Value::Field {
                    domain_type: bd,
                    codomain_type: bc,
                    source: bs,
                    lambda: bl,
                },
            ) => ad == bd && ac == bc && as_ == bs && al == bl,
            (
                Value::Lambda {
                    params: ap,
                    body: ab,
                    captures: ac,
                },
                Value::Lambda {
                    params: bp,
                    body: bb,
                    captures: bc,
                },
            ) => {
                ap == bp && ab.content_hash == bb.content_hash && {
                    let a_caps = sorted_captures(ac);
                    let b_caps = sorted_captures(bc);
                    a_caps.len() == b_caps.len()
                        && a_caps
                            .iter()
                            .zip(b_caps.iter())
                            .all(|((aid, av), (bid, bv))| aid == bid && av == bv)
                }
            }
            (
                Value::Complex {
                    re: ar,
                    im: ai,
                    dimension: ad,
                },
                Value::Complex {
                    re: br,
                    im: bi,
                    dimension: bd,
                },
            ) => float_identity::same(*ar, *br) && float_identity::same(*ai, *bi) && ad == bd,
            (
                Value::Orientation {
                    w: aw,
                    x: ax,
                    y: ay,
                    z: az,
                },
                Value::Orientation {
                    w: bw,
                    x: bx,
                    y: by,
                    z: bz,
                },
            ) => {
                float_identity::same(*aw, *bw)
                    && float_identity::same(*ax, *bx)
                    && float_identity::same(*ay, *by)
                    && float_identity::same(*az, *bz)
            }
            (
                Value::Frame {
                    origin: ao,
                    basis: ab,
                },
                Value::Frame {
                    origin: bo,
                    basis: bb,
                },
            ) => ao == bo && ab == bb,
            (
                Value::Transform {
                    rotation: ar,
                    translation: at,
                },
                Value::Transform {
                    rotation: br,
                    translation: bt,
                },
            ) => ar == br && at == bt,
            (
                Value::Plane {
                    origin: ao,
                    normal: an,
                },
                Value::Plane {
                    origin: bo,
                    normal: bn,
                },
            ) => ao == bo && an == bn,
            (
                Value::Axis {
                    origin: ao,
                    direction: ad,
                },
                Value::Axis {
                    origin: bo,
                    direction: bd,
                },
            ) => ao == bo && ad == bd,
            (
                Value::BoundingBox {
                    min: amin,
                    max: amax,
                },
                Value::BoundingBox {
                    min: bmin,
                    max: bmax,
                },
            ) => amin == bmin && amax == bmax,
            (
                Value::Range {
                    lower: al,
                    upper: au,
                    lower_inclusive: ali,
                    upper_inclusive: aui,
                },
                Value::Range {
                    lower: bl,
                    upper: bu,
                    lower_inclusive: bli,
                    upper_inclusive: bui,
                },
            ) => {
                // Defensive re-normalization: None bounds → inclusive=false
                let (ali, aui) = normalize_range_flags(al, au, *ali, *aui);
                let (bli, bui) = normalize_range_flags(bl, bu, *bli, *bui);
                al == bl && au == bu && ali == bli && aui == bui
            }
            (Value::Matrix(a), Value::Matrix(b)) => a == b,
            (Value::SampledField(a), Value::SampledField(b)) => a == b,
            (Value::StructureInstance(a), Value::StructureInstance(b)) => {
                // `@@materialized_annotations` overlay excluded from equality
                // (PRD §5 cache-key: only name+version+user-fields matter).
                if a.type_name != b.type_name || a.version != b.version {
                    return false;
                }
                let count_a = user_fields(a).count();
                let count_b = user_fields(b).count();
                if count_a != count_b {
                    return false;
                }
                user_fields(a).all(|(k, v)| b.fields.get(k) == Some(v))
            }
            (
                Value::GeometryHandle {
                    realization_ref: rr_a,
                    upstream_values_hash: h_a,
                    ..
                },
                Value::GeometryHandle {
                    realization_ref: rr_b,
                    upstream_values_hash: h_b,
                    ..
                },
            ) => rr_a == rr_b && h_a == h_b,
            (
                Value::AffineMap {
                    linear: la,
                    translation: ta,
                },
                Value::AffineMap {
                    linear: lb,
                    translation: tb,
                },
            ) => {
                // Bit-identity equality: +0.0 != -0.0, every NaN is one value
                la.iter()
                    .zip(lb.iter())
                    .all(|(ra, rb)| float_identity::same_slices(ra, rb))
                    && float_identity::same_slices(ta, tb)
            }
            // Value::Selector equality goes through content_hash (Lambda-body pattern):
            // LeafQuery carries f64, so derived PartialEq would make NaN-bearing selectors
            // non-reflexive — breaking Value's `impl Eq`. content_hash reads every
            // float through float_identity.
            (Value::Selector(a), Value::Selector(b)) => {
                a.content_hash() == b.content_hash() // task 4116 / α
            }
            (Value::Direction(a), Value::Direction(b)) => {
                // Bit-identity equality (mirrors Orientation). Agrees with the cmp
                // arm's total_cmp ordering. MANDATORY: without this arm equal
                // Directions fall to `_ => false` below and compare UNEQUAL.
                a.components().map(f64::to_bits) == b.components().map(f64::to_bits)
            }
            (Value::Undef, Value::Undef) => true,
            // Feature: structural equality (FeatureId derives Eq; no float/NaN concern).
            // MANDATORY: without this arm equal Features fall to `_ => false` and compare UNEQUAL.
            (Value::Feature(a), Value::Feature(b)) => a == b, // task 4808 / P1 γ
            // Geometry: equal trees, equal content (computed once at construction).
            (Value::Geometry(a), Value::Geometry(b)) => a.content() == b.content(),
            _ => false,
        }
    }
}

impl Eq for Value {}

impl PartialOrd for Value {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Total order for `Value`, consistent with `impl PartialEq for Value`.
///
/// Float-bearing variants order their floats by `float_identity::order`, IEEE
/// 754 `total_cmp()` over the canonical floats: `-0.0` sorts just below `+0.0`,
/// and every NaN, of any payload or sign, is one value after `+Infinity`.
///
/// **Eq/Ord contract:** `a == b` iff `a.cmp(&b) == Ordering::Equal`, since
/// `float_identity::order` is `Equal` exactly when `float_identity::same`
/// holds.
impl Ord for Value {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;

        // Type-tag discriminant for cross-type ordering:
        // Undef=0, Bool=1, Int=2, Real=3, Scalar=4, String=5, Enum=6, List=7, Set=8, Map=9, Option=10, Field=11, Lambda=12, Tensor=13, Complex=14, Orientation=15, Range=16, Point=17, Vector=18, Matrix=19, Frame=20, Transform=21, Plane=22, Axis=23, BoundingBox=24, SampledField=25, StructureInstance=26, GeometryHandle=27, AffineMap=28, Selector=29, Direction=30, Feature=31, Geometry=32
        fn type_tag(v: &Value) -> u8 {
            match v {
                Value::Undef => 0,
                Value::Bool(_) => 1,
                Value::Int(_) => 2,
                Value::Real(_) => 3,
                Value::Scalar { .. } => 4,
                Value::String(_) => 5,
                Value::Enum { .. } => 6,
                Value::List(_) => 7,
                Value::Set(_) => 8,
                Value::Map(_) => 9,
                Value::Option(_) => 10,
                Value::Field { .. } => 11,
                Value::Lambda { .. } => 12,
                Value::Tensor(_) => 13,
                Value::Complex { .. } => 14,
                Value::Orientation { .. } => 15,
                Value::Range { .. } => 16,
                Value::Point(_) => 17,
                Value::Vector(_) => 18,
                Value::Matrix(_) => 19,
                Value::Frame { .. } => 20,
                Value::Transform { .. } => 21,
                Value::Plane { .. } => 22,
                Value::Axis { .. } => 23,
                Value::BoundingBox { .. } => 24,
                Value::SampledField(_) => 25,
                Value::StructureInstance(_) => 26,
                Value::GeometryHandle { .. } => 27,
                Value::AffineMap { .. } => 28,
                Value::Selector(_) => 29, // task 4116 / α
                Value::Direction(_) => 30, // β / task 4382
                Value::Feature(_) => 31, // task 4808 / P1 γ
                Value::Geometry(_) => 32,
            }
        }

        let tag_a = type_tag(self);
        let tag_b = type_tag(other);

        if tag_a != tag_b {
            return tag_a.cmp(&tag_b);
        }

        // Same type — compare within type
        match (self, other) {
            (Value::Undef, Value::Undef) => Ordering::Equal,
            (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
            (Value::Int(a), Value::Int(b)) => a.cmp(b),
            (Value::Real(a), Value::Real(b)) => {
                // IEEE 754 total order over the canonical floats — see the
                // module-level "Float ordering strategy" note.
                float_identity::order(*a, *b)
            }
            (
                Value::Scalar {
                    si_value: a,
                    dimension: ad,
                },
                Value::Scalar {
                    si_value: b,
                    dimension: bd,
                },
            ) => {
                // Compare by dimension first, then by value with IEEE 754 total order
                ad.cmp(bd).then_with(|| float_identity::order(*a, *b))
            }
            (Value::String(a), Value::String(b)) => a.cmp(b),
            (
                Value::Enum {
                    type_name: a,
                    variant: av,
                    payload: ap,
                },
                Value::Enum {
                    type_name: b,
                    variant: bv,
                    payload: bp,
                },
            ) => {
                // Sort both payload vecs by field name; compare lexicographically
                // by (field_name, value) — mirrors the StructureInstance arm
                // below, preserving the a==b ↔ cmp==Equal contract.
                let mut ae: Vec<(&String, &Value)> = ap.iter().map(|(k, v)| (k, v)).collect();
                ae.sort_by(|x, y| x.0.cmp(y.0));
                let mut be: Vec<(&String, &Value)> = bp.iter().map(|(k, v)| (k, v)).collect();
                be.sort_by(|x, y| x.0.cmp(y.0));
                a.cmp(b).then_with(|| av.cmp(bv)).then_with(|| ae.cmp(&be))
            }
            (Value::List(a), Value::List(b)) => a.cmp(b),
            (Value::Tensor(a), Value::Tensor(b)) => a.cmp(b),
            (Value::Point(a), Value::Point(b)) => a.cmp(b),
            (Value::Vector(a), Value::Vector(b)) => a.cmp(b),
            (Value::Set(a), Value::Set(b)) => a.cmp(b),
            (Value::Map(a), Value::Map(b)) => {
                // Lexicographic on (key, value) pairs in sorted key order
                a.iter().cmp(b.iter())
            }
            (Value::Option(a), Value::Option(b)) => a.cmp(b),
            (
                Value::Field {
                    domain_type: ad,
                    codomain_type: ac,
                    source: as_,
                    lambda: al,
                },
                Value::Field {
                    domain_type: bd,
                    codomain_type: bc,
                    source: bs,
                    lambda: bl,
                },
            ) => qualified(ad)
                .cmp(&qualified(bd))
                .then_with(|| qualified(ac).cmp(&qualified(bc)))
                .then_with(|| format!("{:?}", as_).cmp(&format!("{:?}", bs)))
                .then_with(|| al.cmp(bl)),
            (
                Value::Lambda {
                    params: ap,
                    body: ab,
                    captures: ac,
                },
                Value::Lambda {
                    params: bp,
                    body: bb,
                    captures: bc,
                },
            ) => ap
                .cmp(bp)
                .then_with(|| ab.content_hash.0.cmp(&bb.content_hash.0))
                .then_with(|| sorted_captures(ac).cmp(&sorted_captures(bc))),
            (
                Value::Complex {
                    re: ar,
                    im: ai,
                    dimension: ad,
                },
                Value::Complex {
                    re: br,
                    im: bi,
                    dimension: bd,
                },
            ) => ad
                .cmp(bd)
                .then_with(|| float_identity::order(*ar, *br))
                .then_with(|| float_identity::order(*ai, *bi)),
            (
                Value::Orientation {
                    w: aw,
                    x: ax,
                    y: ay,
                    z: az,
                },
                Value::Orientation {
                    w: bw,
                    x: bx,
                    y: by,
                    z: bz,
                },
            ) => {
                // Lexicographic: w → x → y → z (float_identity::order per component)
                float_identity::order(*aw, *bw)
                    .then_with(|| float_identity::order(*ax, *bx))
                    .then_with(|| float_identity::order(*ay, *by))
                    .then_with(|| float_identity::order(*az, *bz))
            }
            (
                Value::Range {
                    lower: al,
                    upper: au,
                    lower_inclusive: ali,
                    upper_inclusive: aui,
                },
                Value::Range {
                    lower: bl,
                    upper: bu,
                    lower_inclusive: bli,
                    upper_inclusive: bui,
                },
            ) => {
                // Defensive re-normalization: None bounds → inclusive=false
                let (ali, aui) = normalize_range_flags(al, au, *ali, *aui);
                let (bli, bui) = normalize_range_flags(bl, bu, *bli, *bui);
                ali.cmp(&bli)
                    .then_with(|| al.cmp(bl))
                    .then_with(|| aui.cmp(&bui))
                    .then_with(|| au.cmp(bu))
            }
            (Value::Matrix(a), Value::Matrix(b)) => a.cmp(b),
            (
                Value::Frame {
                    origin: ao,
                    basis: ab,
                },
                Value::Frame {
                    origin: bo,
                    basis: bb,
                },
            ) => ao.cmp(bo).then_with(|| ab.cmp(bb)),
            (
                Value::Transform {
                    rotation: ar,
                    translation: at,
                },
                Value::Transform {
                    rotation: br,
                    translation: bt,
                },
            ) => ar.cmp(br).then_with(|| at.cmp(bt)),
            (
                Value::Plane {
                    origin: ao,
                    normal: an,
                },
                Value::Plane {
                    origin: bo,
                    normal: bn,
                },
            ) => ao.cmp(bo).then_with(|| an.cmp(bn)),
            (
                Value::Axis {
                    origin: ao,
                    direction: ad,
                },
                Value::Axis {
                    origin: bo,
                    direction: bd,
                },
            ) => ao.cmp(bo).then_with(|| ad.cmp(bd)),
            (
                Value::BoundingBox {
                    min: amin,
                    max: amax,
                },
                Value::BoundingBox {
                    min: bmin,
                    max: bmax,
                },
            ) => amin.cmp(bmin).then_with(|| amax.cmp(bmax)),
            (Value::SampledField(a), Value::SampledField(b)) => a.cmp(b),
            (Value::StructureInstance(a), Value::StructureInstance(b)) => {
                // Ordering must agree with PartialEq (Eq/Ord contract) and be
                // field-insertion-order-independent: compare name, then
                // version, then the sorted-by-key (key, value) pairs.
                // `type_id` is excluded — it is per-Engine ephemeral.
                // `@@materialized_annotations` overlay excluded (agrees with PartialEq).
                let mut ae: Vec<(&String, &Value)> = user_fields(a).collect();
                ae.sort_by(|x, y| x.0.cmp(y.0));
                let mut be: Vec<(&String, &Value)> = user_fields(b).collect();
                be.sort_by(|x, y| x.0.cmp(y.0));
                a.type_name
                    .cmp(&b.type_name)
                    .then_with(|| a.version.cmp(&b.version))
                    .then_with(|| ae.cmp(&be))
            }
            (
                Value::GeometryHandle {
                    realization_ref: rr_a,
                    upstream_values_hash: h_a,
                    ..
                },
                Value::GeometryHandle {
                    realization_ref: rr_b,
                    upstream_values_hash: h_b,
                    ..
                },
            ) => {
                // kernel_handle excluded (ephemeral); Eq/Ord contract: Equal iff ==
                rr_a.entity
                    .cmp(&rr_b.entity)
                    .then_with(|| rr_a.index.cmp(&rr_b.index))
                    .then_with(|| h_a.cmp(h_b))
            }
            (
                Value::AffineMap {
                    linear: la,
                    translation: ta,
                },
                Value::AffineMap {
                    linear: lb,
                    translation: tb,
                },
            ) => {
                // Lexicographic: row 0 → row 1 → row 2 (each element by
                // float_identity::order), then translation[0..2]. Agrees with
                // PartialEq.
                la.iter()
                    .zip(lb.iter())
                    .map(|(ra, rb)| float_identity::order_slices(ra, rb))
                    .chain(std::iter::once(float_identity::order_slices(ta, tb)))
                    .find(|c| c.is_ne())
                    .unwrap_or(Ordering::Equal)
            }
            // Selector ordering: compare by content_hash bytes (same pattern as Lambda body).
            // Eq/Ord contract: Equal iff == (both delegate to content_hash).
            (Value::Selector(a), Value::Selector(b)) => {
                a.content_hash().0.cmp(&b.content_hash().0) // task 4116 / α
            }
            (Value::Direction(a), Value::Direction(b)) => {
                // Lexicographic: x → y → z (IEEE 754 total_cmp per component).
                // Agrees with bit-identity PartialEq. MANDATORY: without this arm
                // two distinct Directions fall to `_ => unreachable!` below and PANIC.
                let ([ax, ay, az], [bx, by, bz]) = (a.components(), b.components());
                ax.total_cmp(&bx)
                    .then_with(|| ay.total_cmp(&by))
                    .then_with(|| az.total_cmp(&bz))
            }
            // Feature ordering: compare by content_hash_bytes (injective encoding keeps Eq/Ord consistent).
            // FeatureId has no Ord derive; ordering by bytes is the only sound option here.
            // MANDATORY: without this arm two distinct Features fall to `_ => unreachable!` and PANIC.
            (Value::Feature(a), Value::Feature(b)) => a.content_hash_bytes().cmp(&b.content_hash_bytes()), // task 4808 / P1 γ
            // Geometry ordering: by content, so Equal iff ==.
            (Value::Geometry(a), Value::Geometry(b)) => a.content().0.cmp(&b.content().0),
            _ => unreachable!("same type tag but different variants"),
        }
    }
}

#[cfg(test)]
mod tests;
