//! ComputeNode trampoline and registration for the `"shell-extract::extract"`
//! target (task γ, #3834).
//!
//! See `docs/prds/v0_4/shell-extract-engine-bridge.md` §4–§8 and
//! `docs/prds/v0_3/compute-node-contract.md` §4 for the full specification.
//!
//! # Dual-source SDF input (task ε, #4511)
//!
//! The trampoline implements the dual-source SDF selection specified in
//! `docs/prds/v0_6/realization-read-api.md` §9 task ε / D3:
//!
//! 1. **Prefer `realization_inputs[0].sdf()`** when the handle is present and
//!    its content is `RealizedContent::Sdf`.
//! 2. **Fall back to `value_inputs[1]`** (`Value::SampledField`) — the
//!    production slab path (task γ, #3834), retained as the live route until
//!    real-body realization wiring lands in task ζ (#4091).
//! 3. **Fail** with a dual-source diagnostic when neither is available.
//!
//! Realization-read API migration history (task ids, not Greek letters — two
//! PRDs' namespaces collide): α=#4507, β=#4508, δ=#4510, γ=#4514, ε=#4511.
//! See `docs/prds/v0_6/realization-read-api.md` for the full migration plan.
//!
//! # Value codec and fold
//!
//! Besides the trampoline and its registration, this module owns the one
//! lossless, strict `ShellExtractionResult` ⇄ `Value` codec
//! (`shell_extraction_result_to_value` / `value_to_shell_extraction_result`,
//! built on the private `ValueCodec` trait), and the fold of a cached result's
//! naming records into a `TopologyAttributeTable`
//! (`fold_mid_surface_attributes_into_table`), which reads through that same
//! decode.
//!
//! # Cancellation granularity
//!
//! Per PRD §11 OQ-5 (decided during γ, #3834): cancellation is polled at
//! each of the five phase boundaries (medial-mask, mid-surface, prune, mesh,
//! segment) rather than per-voxel. Per-phase polling is sufficient for
//! sub-100ms synthetic-slab runs; tighter inner-loop granularity can land in
//! a follow-up task without interface breakage.

mod phase_diagnostics;

use std::fmt;
use std::hash::{Hash, Hasher};

use reify_core::persistent_cache::PersistentlyCacheable;
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, Severity, SourceSpan};
use reify_ir::{
    FeatureId, GeometryHandleId, KernelHandle, KernelId, ModEntry, OpaqueState, PersistentMap,
    Role, SampledField, StructureInstanceData, TopologyAttribute, TopologyAttributeTable, Value,
};
use reify_shell_extract::{
    MedialOptions, MesherOptions, MidSurfaceAttributes, MidSurfaceEdgeRecord, MidSurfaceMesh,
    MidSurfaceOptions, PruneOptions, RegionClassification, RegionInfo, SegmentationOptions,
    SegmentationResult, ShellExtractionResult, ShellExtractionResultError, SingleBodyMask,
    compute_medial_mask, extract_mid_surface, mesh_mid_surface, populate_mid_surface_attributes,
    prune_branches, segment_regions,
};

use crate::Engine;
use crate::compute_targets::stdlib_inputs::{
    DecodeStdlibInput, InputDecodeError, ShellExtractOptions,
};
use crate::engine_compute::{ComputeFn, ComputeOutcome, RealizationReadHandle};
use crate::graph::CancellationHandle;

// ── ShellExtractionResult ⇄ Value codec ──────────────────────────────────────
//
// One encode/decode pair between a `ShellExtractionResult` and the
// `Value::StructureInstance("ShellExtractionResult")` the compute cache holds.
// Every value, scalar or record, goes through `ValueCodec`; the structure type
// names and field keys live once, in `ty` and `field`, and both directions
// read them.

/// Structure and enum type names of the encoded `Value`.
mod ty {
    pub(super) const RESULT: &str = "ShellExtractionResult";
    pub(super) const MID_SURFACE: &str = "MidSurfaceMesh";
    pub(super) const SEGMENTATION: &str = "SegmentationResult";
    pub(super) const REGION: &str = "RegionInfo";
    pub(super) const NAMING: &str = "MidSurfaceAttributes";
    pub(super) const FACE_RECORD: &str = "MidSurfaceFaceRecord";
    pub(super) const EDGE_RECORD: &str = "MidSurfaceEdgeRecord";
    pub(super) const MOD_ENTRY: &str = "ModEntry";
    pub(super) const DIAGNOSTIC: &str = "Diagnostic";
    pub(super) const DIAGNOSTIC_LABEL: &str = "DiagnosticLabel";
    pub(super) const REGION_CLASSIFICATION: &str = "RegionClassification";
    pub(super) const SEVERITY: &str = "Severity";
    pub(super) const DIAGNOSTIC_CODE: &str = "DiagnosticCode";
}

/// Field keys of the encoded `Value`'s structures.
mod field {
    pub(super) const MID_SURFACE: &str = "mid_surface";
    pub(super) const SEGMENTATION: &str = "segmentation";
    pub(super) const NAMING: &str = "naming";
    pub(super) const SOLVE_TIME_MS: &str = "solve_time_ms";
    pub(super) const DIAGNOSTICS: &str = "diagnostics";
    pub(super) const VERTICES: &str = "vertices";
    pub(super) const TRIANGLES: &str = "triangles";
    pub(super) const THICKNESS: &str = "thickness";
    pub(super) const REGIONS: &str = "regions";
    pub(super) const VERTEX_LABELS: &str = "vertex_labels";
    pub(super) const TRIANGLE_LABELS: &str = "triangle_labels";
    pub(super) const LABEL: &str = "label";
    pub(super) const VOXELS: &str = "voxels";
    pub(super) const MEAN_THICKNESS: &str = "mean_thickness";
    pub(super) const EXTENT: &str = "extent";
    pub(super) const THICKNESS_EXTENT_RATIO: &str = "thickness_extent_ratio";
    pub(super) const CLASSIFICATION: &str = "classification";
    pub(super) const FACE_COUNT: &str = "face_count";
    pub(super) const EDGE_COUNT: &str = "edge_count";
    pub(super) const FACE_RECORDS: &str = "face_records";
    pub(super) const EDGES: &str = "edges";
    pub(super) const FEATURE_ID: &str = "feature_id";
    pub(super) const LOCAL_INDEX: &str = "local_index";
    pub(super) const USER_LABEL: &str = "user_label";
    pub(super) const MOD_HISTORY: &str = "mod_history";
    pub(super) const REGION_PAIR: &str = "region_pair";
    pub(super) const SPLITTING_FEATURE_ID: &str = "splitting_feature_id";
    pub(super) const SPLIT_INDEX: &str = "split_index";
    pub(super) const SEVERITY: &str = "severity";
    pub(super) const MESSAGE: &str = "message";
    pub(super) const LABELS: &str = "labels";
    pub(super) const CODE: &str = "code";
    pub(super) const CANDIDATES: &str = "candidates";
    pub(super) const START: &str = "start";
    pub(super) const END: &str = "end";
}

/// Why a `Value` is not the encoding of a `ShellExtractionResult`.
#[derive(Debug)]
struct ShellValueDecodeError {
    /// Innermost step first: steps are pushed while the error unwinds.
    path: Vec<PathStep>,
    problem: Problem,
}

#[derive(Debug)]
enum PathStep {
    Field(&'static str),
    Index(usize),
}

#[derive(Debug)]
enum Problem {
    Missing,
    WrongKind {
        expected: &'static str,
        found: String,
    },
    OutOfRange {
        expected: &'static str,
        found: i64,
    },
    WrongArity {
        expected: usize,
        found: usize,
    },
    UnknownName {
        kind: &'static str,
        name: String,
    },
    CountMismatch {
        stated: usize,
        actual: usize,
    },
    InvalidResult(ShellExtractionResultError),
}

type Decoded<T> = Result<T, ShellValueDecodeError>;

impl ShellValueDecodeError {
    fn at_field(mut self, name: &'static str) -> Self {
        self.path.push(PathStep::Field(name));
        self
    }

    fn at_index(mut self, index: usize) -> Self {
        self.path.push(PathStep::Index(index));
        self
    }

    /// Where in the `Value` the problem sits, as `naming.edges[2].region_pair`;
    /// `<result>` for the root itself.
    fn location(&self) -> String {
        if self.path.is_empty() {
            return "<result>".to_string();
        }
        self.path
            .iter()
            .rev()
            .enumerate()
            .map(|(position, step)| match step {
                PathStep::Field(name) if position == 0 => name.to_string(),
                PathStep::Field(name) => format!(".{name}"),
                PathStep::Index(index) => format!("[{index}]"),
            })
            .collect()
    }
}

impl From<Problem> for ShellValueDecodeError {
    fn from(problem: Problem) -> Self {
        Self {
            path: vec![],
            problem,
        }
    }
}

impl fmt::Display for ShellValueDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.location(), self.problem)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Missing => f.write_str("field is missing"),
            Problem::WrongKind { expected, found } => {
                write!(f, "expected {expected}, found {found}")
            }
            Problem::OutOfRange { expected, found } => {
                write!(f, "{found} is out of range for {expected}")
            }
            Problem::WrongArity { expected, found } => {
                write!(f, "expected {expected} elements, found {found}")
            }
            Problem::UnknownName { kind, name } => write!(f, "unknown {kind} `{name}`"),
            Problem::CountMismatch { stated, actual } => {
                write!(f, "states {stated} records but lists {actual}")
            }
            Problem::InvalidResult(error) => error.fmt(f),
        }
    }
}

fn wrong_kind(expected: &'static str, found: &Value) -> ShellValueDecodeError {
    let found = match found {
        Value::StructureInstance(data) => data.type_name.clone(),
        other => other.kind_name().to_string(),
    };
    Problem::WrongKind { expected, found }.into()
}

fn unknown_name(kind: &'static str, name: &str) -> ShellValueDecodeError {
    Problem::UnknownName {
        kind,
        name: name.to_string(),
    }
    .into()
}

/// A type with one `Value` encoding and the strict decode of it.
trait ValueCodec: Sized {
    fn to_value(&self) -> Value;
    fn from_value(value: &Value) -> Decoded<Self>;
}

impl ValueCodec for f64 {
    fn to_value(&self) -> Value {
        Value::Real(*self)
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        match value {
            Value::Real(real) => Ok(*real),
            other => Err(wrong_kind("Real", other)),
        }
    }
}

/// Integers are `Value::Int`; decode range-checks and never wraps.
///
/// Encode is lossless for every value that fits `i64`. A `u64` or `usize` past
/// `i64::MAX` (for milliseconds, 292 million years) cannot be carried: it
/// saturates and logs a `warn`, rather than panicking on a result that may
/// have been read back from a corrupt on-disk entry.
macro_rules! int_codec {
    ($($int:ty),+) => {$(
        impl ValueCodec for $int {
            fn to_value(&self) -> Value {
                Value::Int(i64::try_from(*self).unwrap_or_else(|_| {
                    tracing::warn!(
                        value = %self,
                        "{} exceeds i64::MAX; the shell-extract Value saturates it",
                        stringify!($int),
                    );
                    i64::MAX
                }))
            }

            fn from_value(value: &Value) -> Decoded<Self> {
                match value {
                    Value::Int(int) => <$int>::try_from(*int).map_err(|_| {
                        Problem::OutOfRange { expected: stringify!($int), found: *int }.into()
                    }),
                    other => Err(wrong_kind("Int", other)),
                }
            }
        }
    )+};
}

int_codec!(u32, i32, u64, usize);

impl ValueCodec for String {
    fn to_value(&self) -> Value {
        Value::String(self.clone())
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        match value {
            Value::String(string) => Ok(string.clone()),
            other => Err(wrong_kind("String", other)),
        }
    }
}

impl ValueCodec for FeatureId {
    fn to_value(&self) -> Value {
        Value::Feature(self.clone())
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        match value {
            Value::Feature(feature_id) => Ok(feature_id.clone()),
            other => Err(wrong_kind("Feature", other)),
        }
    }
}

impl<T: ValueCodec> ValueCodec for Option<T> {
    fn to_value(&self) -> Value {
        Value::Option(self.as_ref().map(|inner| Box::new(inner.to_value())))
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        match value {
            Value::Option(inner) => inner.as_deref().map(T::from_value).transpose(),
            other => Err(wrong_kind("Option", other)),
        }
    }
}

fn encode_list<T>(items: &[T], encode: impl Fn(&T) -> Value) -> Value {
    Value::List(items.iter().map(encode).collect())
}

fn decode_list<T>(value: &Value, decode: impl Fn(&Value) -> Decoded<T>) -> Decoded<Vec<T>> {
    let Value::List(items) = value else {
        return Err(wrong_kind("List", value));
    };
    items
        .iter()
        .enumerate()
        .map(|(index, item)| decode(item).map_err(|error| error.at_index(index)))
        .collect()
}

impl<T: ValueCodec> ValueCodec for Vec<T> {
    fn to_value(&self) -> Value {
        encode_list(self, T::to_value)
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        decode_list(value, T::from_value)
    }
}

/// A fixed-arity row: a list of exactly `N` elements, decoded straight into the
/// array (a mesh holds one row per vertex and triangle, so no `Vec` per row).
///
/// `T: Default` fills the slots after a failed element; the first failure is
/// the one reported and the filled row is discarded.
impl<T: ValueCodec + Default, const N: usize> ValueCodec for [T; N] {
    fn to_value(&self) -> Value {
        encode_list(self, T::to_value)
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let Value::List(items) = value else {
            return Err(wrong_kind("List", value));
        };
        if items.len() != N {
            return Err(Problem::WrongArity {
                expected: N,
                found: items.len(),
            }
            .into());
        }
        let mut first_failure = None;
        let row = std::array::from_fn(|index| {
            T::from_value(&items[index]).unwrap_or_else(|error| {
                first_failure.get_or_insert(error.at_index(index));
                T::default()
            })
        });
        match first_failure {
            Some(failure) => Err(failure),
            None => Ok(row),
        }
    }
}

fn structure<const N: usize>(type_name: &str, fields: [(&'static str, Value); N]) -> Value {
    let mut map = PersistentMap::default();
    for (key, value) in fields {
        map.insert(key.to_string(), value);
    }
    Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        type_name, map,
    )))
}

/// A `StructureInstance` of a checked type name, read field by field.
struct Record<'a>(&'a StructureInstanceData);

impl<'a> Record<'a> {
    fn open(value: &'a Value, type_name: &'static str) -> Decoded<Self> {
        match value {
            Value::StructureInstance(data) if data.type_name == type_name => Ok(Self(data)),
            other => Err(wrong_kind(type_name, other)),
        }
    }

    fn raw(&self, key: &'static str) -> Decoded<&'a Value> {
        self.0
            .fields
            .get(key)
            .ok_or_else(|| ShellValueDecodeError::from(Problem::Missing).at_field(key))
    }

    fn field_with<T>(
        &self,
        key: &'static str,
        decode: impl FnOnce(&Value) -> Decoded<T>,
    ) -> Decoded<T> {
        decode(self.raw(key)?).map_err(|error| error.at_field(key))
    }

    fn field<T: ValueCodec>(&self, key: &'static str) -> Decoded<T> {
        self.field_with(key, T::from_value)
    }

    fn check_count(&self, key: &'static str, actual: usize) -> Decoded<()> {
        let stated: usize = self.field(key)?;
        if stated == actual {
            Ok(())
        } else {
            Err(
                ShellValueDecodeError::from(Problem::CountMismatch { stated, actual })
                    .at_field(key),
            )
        }
    }
}

fn enum_value(type_name: &str, variant: &str) -> Value {
    Value::Enum {
        type_name: type_name.to_string(),
        variant: variant.to_string(),
        payload: vec![],
    }
}

fn variant_name<'a>(value: &'a Value, type_name: &'static str) -> Decoded<&'a str> {
    match value {
        Value::Enum {
            type_name: found,
            variant,
            ..
        } if found == type_name => Ok(variant),
        other => Err(wrong_kind(type_name, other)),
    }
}

/// Declare `$list`, the one list of `$enum`'s variants that decode searches.
///
/// The exhaustive `match` makes the compiler reject a list that omits a
/// variant, so a variant added later cannot encode yet fail to decode.
macro_rules! variant_list {
    ($list:ident: $enum:ident { $($variant:ident),+ $(,)? }) => {
        const $list: &[$enum] = &[$($enum::$variant),+];
        const _: fn($enum) = |value| match value {
            $($enum::$variant => ()),+
        };
    };
}

/// Decode an enum value whose variants are named by `name_of`.
fn decode_named<T: Copy>(
    value: &Value,
    type_name: &'static str,
    variants: &[T],
    name_of: fn(T) -> &'static str,
) -> Decoded<T> {
    let name = variant_name(value, type_name)?;
    variants
        .iter()
        .copied()
        .find(|&variant| name_of(variant) == name)
        .ok_or_else(|| unknown_name(type_name, name))
}

impl ValueCodec for MidSurfaceMesh {
    fn to_value(&self) -> Value {
        structure(
            ty::MID_SURFACE,
            [
                (field::VERTICES, self.vertices.to_value()),
                (field::TRIANGLES, self.triangles.to_value()),
                (field::THICKNESS, self.thickness.to_value()),
            ],
        )
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let record = Record::open(value, ty::MID_SURFACE)?;
        Ok(Self {
            vertices: record.field(field::VERTICES)?,
            triangles: record.field(field::TRIANGLES)?,
            thickness: record.field(field::THICKNESS)?,
        })
    }
}

fn classification_name(classification: RegionClassification) -> &'static str {
    match classification {
        RegionClassification::ShellEligible => "ShellEligible",
        RegionClassification::TetEligible => "TetEligible",
        RegionClassification::MixedComponentOfBody => "MixedComponentOfBody",
    }
}

variant_list!(REGION_CLASSIFICATIONS: RegionClassification {
    ShellEligible,
    TetEligible,
    MixedComponentOfBody,
});

impl ValueCodec for RegionClassification {
    fn to_value(&self) -> Value {
        enum_value(ty::REGION_CLASSIFICATION, classification_name(*self))
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        decode_named(
            value,
            ty::REGION_CLASSIFICATION,
            REGION_CLASSIFICATIONS,
            classification_name,
        )
    }
}

impl ValueCodec for RegionInfo {
    fn to_value(&self) -> Value {
        structure(
            ty::REGION,
            [
                (field::LABEL, self.label.to_value()),
                (field::VOXELS, self.voxels.to_value()),
                (field::MEAN_THICKNESS, self.mean_thickness.to_value()),
                (field::EXTENT, self.extent.to_value()),
                (
                    field::THICKNESS_EXTENT_RATIO,
                    self.thickness_extent_ratio.to_value(),
                ),
                (field::CLASSIFICATION, self.classification.to_value()),
            ],
        )
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let record = Record::open(value, ty::REGION)?;
        Ok(Self {
            label: record.field(field::LABEL)?,
            voxels: record.field(field::VOXELS)?,
            mean_thickness: record.field(field::MEAN_THICKNESS)?,
            extent: record.field(field::EXTENT)?,
            thickness_extent_ratio: record.field(field::THICKNESS_EXTENT_RATIO)?,
            classification: record.field(field::CLASSIFICATION)?,
        })
    }
}

impl ValueCodec for SegmentationResult {
    fn to_value(&self) -> Value {
        structure(
            ty::SEGMENTATION,
            [
                (field::REGIONS, self.regions.to_value()),
                (field::VERTEX_LABELS, self.vertex_labels.to_value()),
                (field::TRIANGLE_LABELS, self.triangle_labels.to_value()),
            ],
        )
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let record = Record::open(value, ty::SEGMENTATION)?;
        Ok(Self {
            regions: record.field(field::REGIONS)?,
            vertex_labels: record.field(field::VERTEX_LABELS)?,
            triangle_labels: record.field(field::TRIANGLE_LABELS)?,
        })
    }
}

impl ValueCodec for ModEntry {
    fn to_value(&self) -> Value {
        structure(
            ty::MOD_ENTRY,
            [
                (
                    field::SPLITTING_FEATURE_ID,
                    self.splitting_feature_id.to_value(),
                ),
                (field::SPLIT_INDEX, self.split_index.to_value()),
            ],
        )
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let record = Record::open(value, ty::MOD_ENTRY)?;
        Ok(Self {
            splitting_feature_id: record.field(field::SPLITTING_FEATURE_ID)?,
            split_index: record.field(field::SPLIT_INDEX)?,
        })
    }
}

/// The fields a face record and an edge record share. The role is not one of
/// them: it is implied by the list the record sits in.
fn attribute_fields(attribute: &TopologyAttribute) -> [(&'static str, Value); 4] {
    [
        (field::FEATURE_ID, attribute.feature_id.to_value()),
        (field::LOCAL_INDEX, attribute.local_index.to_value()),
        (field::USER_LABEL, attribute.user_label.to_value()),
        (field::MOD_HISTORY, attribute.mod_history.to_value()),
    ]
}

fn decode_attribute(record: &Record, role: Role) -> Decoded<TopologyAttribute> {
    Ok(TopologyAttribute {
        feature_id: record.field(field::FEATURE_ID)?,
        role,
        local_index: record.field(field::LOCAL_INDEX)?,
        user_label: record.field(field::USER_LABEL)?,
        mod_history: record.field(field::MOD_HISTORY)?,
    })
}

fn encode_face_record(attribute: &TopologyAttribute) -> Value {
    structure(ty::FACE_RECORD, attribute_fields(attribute))
}

fn decode_face_record(value: &Value) -> Decoded<TopologyAttribute> {
    decode_attribute(&Record::open(value, ty::FACE_RECORD)?, Role::MidSurfaceFace)
}

impl ValueCodec for MidSurfaceEdgeRecord {
    fn to_value(&self) -> Value {
        let [feature_id, local_index, user_label, mod_history] = attribute_fields(&self.attribute);
        let (first, second) = self.region_pair;
        structure(
            ty::EDGE_RECORD,
            [
                feature_id,
                local_index,
                user_label,
                mod_history,
                (field::REGION_PAIR, [first, second].to_value()),
            ],
        )
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let record = Record::open(value, ty::EDGE_RECORD)?;
        let [first, second] = record.field(field::REGION_PAIR)?;
        Ok(Self {
            attribute: decode_attribute(&record, Role::MidSurfaceEdge)?,
            region_pair: (first, second),
        })
    }
}

impl ValueCodec for MidSurfaceAttributes {
    fn to_value(&self) -> Value {
        structure(
            ty::NAMING,
            [
                (field::FACE_COUNT, self.face_records.len().to_value()),
                (field::EDGE_COUNT, self.edges.len().to_value()),
                (
                    field::FACE_RECORDS,
                    encode_list(&self.face_records, encode_face_record),
                ),
                (field::EDGES, self.edges.to_value()),
            ],
        )
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let record = Record::open(value, ty::NAMING)?;
        let face_records = record.field_with(field::FACE_RECORDS, |records| {
            decode_list(records, decode_face_record)
        })?;
        let edges: Vec<MidSurfaceEdgeRecord> = record.field(field::EDGES)?;
        record.check_count(field::FACE_COUNT, face_records.len())?;
        record.check_count(field::EDGE_COUNT, edges.len())?;
        Ok(Self {
            face_records,
            edges,
        })
    }
}

variant_list!(SEVERITIES: Severity { Info, Warning, Error });

impl ValueCodec for Severity {
    fn to_value(&self) -> Value {
        enum_value(ty::SEVERITY, self.as_wire_str())
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        decode_named(value, ty::SEVERITY, SEVERITIES, Severity::as_wire_str)
    }
}

/// A code's stable name is its serde identifier, as in
/// `persistent_cache::diagnostics_wire`.
impl ValueCodec for DiagnosticCode {
    fn to_value(&self) -> Value {
        let name = match serde_json::to_value(self) {
            Ok(serde_json::Value::String(name)) => name,
            other => {
                // The decode rejects this name, so the entry reads as a miss
                // rather than as a hit with the wrong code.
                tracing::warn!(code = ?self, encoded = ?other, "DiagnosticCode has no plain serde name");
                format!("{self:?}")
            }
        };
        enum_value(ty::DIAGNOSTIC_CODE, &name)
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let name = variant_name(value, ty::DIAGNOSTIC_CODE)?;
        serde_json::from_value(serde_json::Value::String(name.to_string()))
            .map_err(|_| unknown_name(ty::DIAGNOSTIC_CODE, name))
    }
}

impl ValueCodec for DiagnosticLabel {
    fn to_value(&self) -> Value {
        structure(
            ty::DIAGNOSTIC_LABEL,
            [
                (field::START, self.span.start.to_value()),
                (field::END, self.span.end.to_value()),
                (field::MESSAGE, self.message.to_value()),
            ],
        )
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let record = Record::open(value, ty::DIAGNOSTIC_LABEL)?;
        Ok(Self {
            span: SourceSpan {
                start: record.field(field::START)?,
                end: record.field(field::END)?,
            },
            message: record.field(field::MESSAGE)?,
        })
    }
}

/// `Diagnostic` is `#[non_exhaustive]`, so decode rebuilds it through its
/// builders.
impl ValueCodec for Diagnostic {
    fn to_value(&self) -> Value {
        structure(
            ty::DIAGNOSTIC,
            [
                (field::SEVERITY, self.severity.to_value()),
                (field::MESSAGE, self.message.to_value()),
                (field::LABELS, self.labels.to_value()),
                (field::CODE, self.code.to_value()),
                (field::CANDIDATES, self.candidates.to_value()),
            ],
        )
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let record = Record::open(value, ty::DIAGNOSTIC)?;
        let message: String = record.field(field::MESSAGE)?;
        let diagnostic = match record.field(field::SEVERITY)? {
            Severity::Info => Diagnostic::info(message),
            Severity::Warning => Diagnostic::warning(message),
            Severity::Error => Diagnostic::error(message),
        };
        let labels: Vec<DiagnosticLabel> = record.field(field::LABELS)?;
        let code: Option<DiagnosticCode> = record.field(field::CODE)?;
        let candidates: Vec<String> = record.field(field::CANDIDATES)?;
        let diagnostic = labels
            .into_iter()
            .fold(diagnostic, Diagnostic::with_label)
            .with_candidates(candidates);
        Ok(match code {
            Some(code) => diagnostic.with_code(code),
            None => diagnostic,
        })
    }
}

impl ValueCodec for ShellExtractionResult {
    fn to_value(&self) -> Value {
        structure(
            ty::RESULT,
            [
                (field::MID_SURFACE, self.mid_surface.to_value()),
                (field::SEGMENTATION, self.segmentation.to_value()),
                (field::NAMING, self.naming.to_value()),
                (field::SOLVE_TIME_MS, self.solve_time_ms.to_value()),
                (field::DIAGNOSTICS, self.diagnostics.to_value()),
            ],
        )
    }

    fn from_value(value: &Value) -> Decoded<Self> {
        let record = Record::open(value, ty::RESULT)?;
        Self::new(
            record.field(field::MID_SURFACE)?,
            record.field(field::SEGMENTATION)?,
            record.field(field::NAMING)?,
            record.field(field::SOLVE_TIME_MS)?,
            record.field(field::DIAGNOSTICS)?,
        )
        .map_err(|error| Problem::InvalidResult(error).into())
    }
}

/// Encode a `ShellExtractionResult` as the `Value` the compute cache holds.
///
/// Lossless: [`value_to_shell_extraction_result`] reproduces `result` field
/// for field. A naming record's `Role` is not encoded; the list it sits in
/// implies it (`face_records` → `MidSurfaceFace`, `edges` →
/// `MidSurfaceEdge`), as `populate_mid_surface_attributes` assigns them.
///
/// Deterministic: every list keeps the result's own index order, so equal
/// results encode to equal `Value`s. `solve_time_ms` is carried as given.
///
/// `engine_admin::parse_shell_extraction_result` reads the `mid_surface`
/// (`MidSurfaceMesh`: `vertices` rows of `Real`, `triangles` rows of `Int`)
/// and `segmentation` (`SegmentationResult.triangle_labels`) shapes; keep them.
///
/// PRD §5 cache-key composition forward link: `shell-extract-engine-bridge.md §5`.
pub(crate) fn shell_extraction_result_to_value(result: &ShellExtractionResult) -> Value {
    result.to_value()
}

/// Decode the `Value` [`shell_extraction_result_to_value`] produced.
///
/// This is the **persistent-cache rehydration bridge** for
/// `"shell-extract::extract"` (task #4071); it mirrors `elastic_result_from_value`
/// in `crates/reify-eval/src/compute_targets/elastic_static.rs`.
///
/// Strict: `None` for a `Value` that is not a faithful encoding — a wrong type
/// name at any structure level, a missing or mistyped field, a wrong row
/// arity, an out-of-range integer, an unknown enum or diagnostic-code name, a
/// `face_count` / `edge_count` that differs from its list, or a result that
/// breaks the mid-surface length invariant. The reason is logged once at
/// `warn`. The caller (persistent_lookup / persistent_write) treats `None` as
/// a miss.
///
/// `feature_id` is read only as `Value::Feature`: the content hash of the
/// cached `Value` changed when it left `Value::String`, so no legacy
/// string-encoded entry shares a key with a current one.
pub(crate) fn value_to_shell_extraction_result(value: &Value) -> Option<ShellExtractionResult> {
    ShellExtractionResult::from_value(value)
        .inspect_err(|error| {
            tracing::warn!(%error, "shell-extract result Value does not decode");
        })
        .ok()
}

// ── Options parsing helper ───────────────────────────────────────────────────

/// The producer options for an `ElasticOptions` value: the three params
/// `shell-extract::extract` reads, decoded by [`ShellExtractOptions`], over
/// the producer defaults for every knob `ElasticOptions` does not declare.
///
/// Mapping per PRD §5:
/// - `shell_threshold` → `SegmentationOptions.shell_threshold`
/// - `shell_voxel_size` → `MedialOptions.distance_tolerance` (proxy), when
///   `some`
/// - `shell_branch_prune_ratio` → `PruneOptions.shell_branch_prune_ratio`
///
/// Returns the five option structs needed by the producer pipeline.
fn parse_elastic_options_from_value(
    opts: &Value,
) -> Result<
    (
        MedialOptions,
        MidSurfaceOptions,
        PruneOptions,
        MesherOptions,
        SegmentationOptions,
    ),
    InputDecodeError,
> {
    let ShellExtractOptions {
        shell_threshold,
        shell_voxel_size,
        shell_branch_prune_ratio,
    } = ShellExtractOptions::decode(opts)?;
    let mut medial_opts = MedialOptions::default();
    if let Some(voxel_size) = shell_voxel_size {
        medial_opts.distance_tolerance = voxel_size;
    }
    let prune_opts = PruneOptions {
        shell_branch_prune_ratio,
        ..PruneOptions::default()
    };
    // γ-trampoline default: relax the angle gate to 10° (vs. the producer's
    // strict 20° FEA default). The trampoline processes arbitrary SDF geometry
    // including coarse synthetic grids; 10° still rejects near-degenerate
    // slivers while accepting the stretched triangles that emerge from
    // anisotropic grid spacings. Callers can override via an ElasticOptions
    // StructureInstance once the options field map exposes min_angle_degrees.
    let mesher_opts = MesherOptions {
        min_angle_degrees: 10.0,
        ..MesherOptions::default()
    };
    let seg_opts = SegmentationOptions { shell_threshold };
    Ok((
        medial_opts,
        MidSurfaceOptions::default(),
        prune_opts,
        mesher_opts,
        seg_opts,
    ))
}

// ── Trampoline ───────────────────────────────────────────────────────────────

/// Why the extraction pipeline stopped before producing a result.
enum Halt {
    Cancelled,
    Failed(Diagnostic),
    /// The options did not decode.
    Decode(InputDecodeError),
}

impl From<InputDecodeError> for Halt {
    fn from(err: InputDecodeError) -> Self {
        Halt::Decode(err)
    }
}

impl From<Diagnostic> for Halt {
    fn from(diagnostic: Diagnostic) -> Self {
        Halt::Failed(diagnostic)
    }
}

fn poll(cancellation: &CancellationHandle) -> Result<(), Halt> {
    if cancellation.is_cancelled() {
        Err(Halt::Cancelled)
    } else {
        Ok(())
    }
}

/// Dual-source SDF read: prefer `realization_inputs[0].sdf()`, fall back to
/// `value_inputs[1]` (`Value::SampledField`) (realization-read-api.md §9 ε /
/// D3, task #4511).
fn select_body_sdf<'a>(
    value_inputs: &'a [Value],
    realization_inputs: &'a [RealizationReadHandle],
) -> Result<&'a SampledField, Diagnostic> {
    if let Some(sdf) = realization_inputs.first().and_then(|h| h.sdf()) {
        return Ok(sdf);
    }
    match value_inputs.get(1) {
        Some(Value::SampledField(sdf)) => Ok(sdf),
        _ => Err(phase_diagnostics::no_body_sdf()),
    }
}

/// Run the five extraction phases over `sdf`, polling `cancellation` before
/// each one.
fn extract_shell(
    sdf: &SampledField,
    opts: &Value,
    cancellation: &CancellationHandle,
) -> Result<ShellExtractionResult, Halt> {
    let (medial_opts, mid_surf_opts, prune_opts, mesher_opts, seg_opts) =
        parse_elastic_options_from_value(opts)?;

    let t_start = std::time::Instant::now();

    poll(cancellation)?;
    let medial_mask = compute_medial_mask(sdf, &medial_opts).map_err(phase_diagnostics::medial)?;

    poll(cancellation)?;
    if medial_mask.voxels.is_empty() {
        return Err(phase_diagnostics::no_medial_axis(&sdf.name).into());
    }
    let raw_mesh = extract_mid_surface(sdf, &medial_mask, &mid_surf_opts)
        .map_err(phase_diagnostics::mid_surface)?;

    poll(cancellation)?;
    let pruned_mesh = prune_branches(&raw_mesh, &prune_opts)
        .map_err(phase_diagnostics::prune)?
        .mesh;

    poll(cancellation)?;
    let meshed = mesh_mid_surface(&pruned_mesh, &mesher_opts)
        .map_err(phase_diagnostics::mesh)?
        .mesh;

    poll(cancellation)?;
    let single_body = SingleBodyMask::new(medial_mask);
    let segmentation = segment_regions(&single_body, &meshed, &seg_opts)
        .map_err(phase_diagnostics::segmentation)?;

    let naming = populate_mid_surface_attributes(
        &FeatureId::realization("synthetic", 0),
        &meshed,
        &segmentation,
    );

    let solve_time_ms = t_start.elapsed().as_millis() as u64;

    let result = ShellExtractionResult::new(meshed, segmentation, naming, solve_time_ms, vec![])
        .map_err(phase_diagnostics::result_assembly)?;
    Ok(result)
}

/// Synchronous compute trampoline for `"shell-extract::extract"`.
///
/// # Inputs
///
/// - `value_inputs[0]`: `Value::StructureInstance("ElasticOptions")`,
///   decoded as [`ShellExtractOptions`]: a missing or malformed param fails
///   coded, and an `Undef` one, or `Undef` options, fails quietly; the
///   `options` parameter stands in when `value_inputs` is empty.
/// - `realization_inputs[0]` *(preferred)*: a [`RealizationReadHandle`] whose
///   `sdf()` returns `Some(&SampledField)` — the body geometry SDF sourced
///   from the realization pipeline (task ε, #4511 / realization-read-api.md §9).
/// - `value_inputs[1]` *(fallback)*: `Value::SampledField` — the slab SDF
///   produced by `build_slab_sdf` in the production FEA path (task γ, #3834).
///   Used when `realization_inputs[0].sdf()` is absent or `None`.
///
/// At least one of the two SDF sources must be present; if neither is, the
/// trampoline returns `ComputeOutcome::Failed` with a dual-source diagnostic.
/// Every failure but an unresolved input carries exactly one coded
/// `Severity::Error` diagnostic.
///
/// # Cancellation
///
/// Polled at each of the five phase boundaries (medial-mask, mid-surface,
/// prune, mesh, segment). Per PRD §11 OQ-5: per-phase polling is sufficient
/// for synthetic-slab runtimes; tighter inner-loop granularity can land in a
/// follow-up task without interface breakage.
pub fn shell_extract_compute_fn(
    value_inputs: &[Value],
    realization_inputs: &[RealizationReadHandle],
    options: &Value,
    _prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    let extracted = select_body_sdf(value_inputs, realization_inputs)
        .map_err(Halt::from)
        .and_then(|sdf| extract_shell(sdf, value_inputs.first().unwrap_or(options), cancellation));

    match extracted {
        Ok(result) => {
            // `.max(1)` guards the division on an empty result.
            let uncompressed_bytes = result.uncompressed_byte_size().max(1);
            let cost_per_byte = (result.solve_time_ms as f64) / (uncompressed_bytes as f64);
            // The measured time differs run to run and feeds only
            // `cost_per_byte`: the cached Value carries 0, so re-dispatches on
            // the same inputs keep one content hash.
            let cached = ShellExtractionResult {
                solve_time_ms: 0,
                ..result
            };
            ComputeOutcome::Completed {
                result: shell_extraction_result_to_value(&cached),
                new_warm_state: None,
                cost_per_byte: Some(cost_per_byte),
                diagnostics: vec![],
                structured_detail: vec![],
            }
        }
        Err(Halt::Cancelled) => ComputeOutcome::Cancelled,
        Err(Halt::Failed(diagnostic)) => ComputeOutcome::Failed {
            diagnostics: vec![diagnostic],
            structured_detail: vec![],
        },
        Err(Halt::Decode(err)) => err.into_failed("shell-extract::extract"),
    }
}

// ── Registration ─────────────────────────────────────────────────────────────

/// Register the `"shell-extract::extract"` trampoline with `engine`.
///
/// Production engines get it through [`Engine::register_production_compute_fns`],
/// the canonical registration bundler. Tests that need only this target call it
/// directly. Panics if `"shell-extract::extract"` is already registered (PRD §4
/// hard-error contract, propagated from `Engine::register_compute_fn`).
pub fn register_shell_extract_compute_fns(engine: &mut Engine) {
    engine.register_compute_fn(
        "shell-extract::extract",
        shell_extract_compute_fn as ComputeFn,
    );
}

// ── ζ §9-dispatch-complete fold hook ─────────────────────────────────────────

/// Mint a deterministic synthetic `GeometryHandleId` for a derived mid-surface
/// entity.
///
/// Packing layout (64 bits):
/// - Bit 63: always 1 — marks this as synthetic (disjoint from OCCT kernel
///   handles, which start at 1 and grow upward, never reaching the high bit).
/// - Bits 62–33: 30-bit FxHash of `feature_id` — disambiguates mid-surfaces
///   from different parent features in the same table.
/// - Bit 32: `is_edge` — separates MidSurfaceFace (0) from MidSurfaceEdge (1)
///   records for the same feature/index.
/// - Bits 31–0: `local_index` — 0-based index within the (feature_id, role)
///   pair.
///
/// Uses `rustc_hash::FxHasher` with default (fixed, zero) seed — NOT
/// `std::collections::hash_map::RandomState` — so IDs are identical across
/// process restarts (required for the step-7 re-derivation round-trip).
fn synthetic_mid_surface_handle_id(
    feature_id: &str,
    is_edge: bool,
    local_index: u32,
) -> GeometryHandleId {
    let mut hasher = rustc_hash::FxHasher::default();
    feature_id.hash(&mut hasher);
    let h = hasher.finish();
    let h30 = h & 0x3FFF_FFFF;
    let id =
        0x8000_0000_0000_0000u64 | (h30 << 33) | ((is_edge as u64) << 32) | (local_index as u64);
    GeometryHandleId(id)
}

/// Fold the naming records of a cached `ShellExtractionResult` `Value` into
/// `table`.
///
/// Decodes the whole result with [`value_to_shell_extraction_result`] and
/// records every `result.naming.face_records` and `result.naming.edges`
/// attribute exactly as decoded, under a deterministic synthetic
/// `GeometryHandleId` (see `synthetic_mid_surface_handle_id`).
///
/// # Error handling
///
/// Mirrors the auxiliary-metadata convention of the existing per-op populators
/// (`populate_extrude/revolve/loft_attributes` in
/// `topology_attribute_propagation.rs`): a `Value` the codec rejects folds
/// nothing (the decode has logged why), and the dispatch never regresses to
/// `Failed`.
///
/// # Hash collision detection
///
/// `synthetic_mid_surface_handle_id` folds the `feature_id` into 30 bits of
/// FxHash.  Two distinct feature_ids that collide in those 30 bits while
/// sharing role and `local_index` would produce the same synthetic
/// `GeometryHandleId`, causing silent data loss.  This is detected at record
/// time: a `tracing::warn!` is emitted when `table.lookup(id)` returns an
/// existing entry whose `feature_id` differs from the incoming one.
/// Practical risk is very low — mid-surface feature_ids per design are few.
///
/// # Re-dispatch and stale entries
///
/// On re-dispatch of the same compute node where the result has *fewer*
/// regions/edges (e.g. a parameter change reduces the region count), synthetic
/// entries from the previous dispatch whose IDs are no longer produced will
/// linger in the table — they are never re-recorded, so the table can reflect
/// the union of all past dispatches rather than exactly the current result.
/// A proper fix requires `TopologyAttributeTable::retain()` or a per-entry
/// remove API, which is out of scope for this task (ζ, #3596).  The gap is
/// latent and non-observable today because `user_label = None` and dot-method
/// selectors fall to `Value::Undef`; it will surface as a phantom
/// `MidSurfaceFace`/`MidSurfaceEdge` target once selector vocab is wired
/// (tasks 2691/2699).
pub(crate) fn fold_mid_surface_attributes_into_table(
    table: &mut TopologyAttributeTable,
    result: &Value,
) {
    let Some(result) = value_to_shell_extraction_result(result) else {
        return;
    };
    let MidSurfaceAttributes {
        face_records,
        edges,
    } = result.naming;
    let faces = face_records.into_iter().map(|attribute| (attribute, false));
    let edges = edges.into_iter().map(|edge| (edge.attribute, true));
    for (attribute, is_edge) in faces.chain(edges) {
        record_mid_surface_attribute(table, attribute, is_edge);
    }
}

fn record_mid_surface_attribute(
    table: &mut TopologyAttributeTable,
    attribute: TopologyAttribute,
    is_edge: bool,
) {
    // `.to_string()` (Display), not `content_hash_bytes()`: the id must stay
    // byte-identical across restarts, and the latter would renumber every
    // existing synthetic handle (Display is stable via the Display↔FromStr
    // round-trip invariant, α #4806).
    let id = synthetic_mid_surface_handle_id(
        &attribute.feature_id.to_string(),
        is_edge,
        attribute.local_index,
    );
    // Interim single-kernel Occt (#4351): mid-surface naming is OCCT-only and
    // outside the resolver / ad-hoc-selector scope threading.
    let kernel_handle = KernelHandle {
        kernel: KernelId::Occt,
        id,
    };
    if let Some(existing) = table.lookup(kernel_handle)
        && existing.feature_id != attribute.feature_id
    {
        tracing::warn!(
            "fold_mid_surface_attributes: id {:#018x} 30-bit FxHash collision: \
             existing feature_id={:?} overwritten by {:?}",
            id.0,
            existing.feature_id,
            attribute.feature_id,
        );
    }
    table.record(kernel_handle, attribute);
}

// ── Unit tests for fold helper ────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use reify_ir::{PersistentMap, StructureTypeId};

    /// Wrap a field map in a `Value::StructureInstance` with `type_id = 0`,
    /// `version = 1`.  Reduces boilerplate in test-fixture builders.
    fn si(type_name: &str, fields: PersistentMap<String, Value>) -> Value {
        Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(0),
            type_name: type_name.to_string(),
            version: 1,
            fields,
        }))
    }

    /// A mid-surface naming record of `role`, as the producer assigns them:
    /// no user label and no modification history.
    fn mid_surface_attribute(
        feature_id: FeatureId,
        role: Role,
        local_index: u32,
    ) -> TopologyAttribute {
        TopologyAttribute {
            feature_id,
            role,
            local_index,
            user_label: None,
            mod_history: vec![],
        }
    }

    /// The encoding of a result with an empty mesh and segmentation (which
    /// `ShellExtractionResult::new` admits) carrying the given face and edge
    /// records, each a `(feature_id, local_index)` pair.
    fn make_result_value(face_records: &[(&str, u32)], edges: &[(&str, u32)]) -> Value {
        let attribute = |&(feature_id, local_index): &(&str, u32), role| {
            let feature_id = feature_id
                .parse::<FeatureId>()
                .expect("test fixture feature_id must be a valid FeatureId");
            mid_surface_attribute(feature_id, role, local_index)
        };
        let naming = MidSurfaceAttributes {
            face_records: face_records
                .iter()
                .map(|record| attribute(record, Role::MidSurfaceFace))
                .collect(),
            edges: edges
                .iter()
                .map(|record| MidSurfaceEdgeRecord {
                    attribute: attribute(record, Role::MidSurfaceEdge),
                    region_pair: (0, 0),
                })
                .collect(),
        };
        let result = ShellExtractionResult::new(
            MidSurfaceMesh {
                vertices: vec![],
                triangles: vec![],
                thickness: vec![],
            },
            SegmentationResult {
                regions: vec![],
                vertex_labels: vec![],
                triangle_labels: vec![],
            },
            naming,
            0,
            vec![],
        )
        .expect("an empty mesh satisfies the length invariant");
        shell_extraction_result_to_value(&result)
    }

    /// step-3: fold_mid_surface_attributes_into_table populates one
    /// MidSurfaceFace per face record and one MidSurfaceEdge per edge record,
    /// with correct feature_id/local_index and high bit set on all IDs.
    #[test]
    fn fold_helper_records_face_and_edge_entries_with_correct_attrs_and_synthetic_ids() {
        let feature_id = "synthetic#realization[0]/mid_surface";
        let face_records = [(feature_id, 0u32), (feature_id, 1u32)];
        let edges = [(feature_id, 0u32)];

        let value = make_result_value(&face_records, &edges);
        let mut table = TopologyAttributeTable::default();
        fold_mid_surface_attributes_into_table(&mut table, &value);

        // (1) One MidSurfaceFace per region
        let face_entries: Vec<_> = table
            .iter()
            .filter(|(_, a)| a.role == Role::MidSurfaceFace)
            .collect();
        assert_eq!(face_entries.len(), 2, "expected 2 MidSurfaceFace entries");
        for (id, attr) in &face_entries {
            assert_eq!(attr.feature_id.to_string(), feature_id);
            assert!(attr.user_label.is_none());
            assert!(attr.mod_history.is_empty());
            // High bit set
            assert_eq!(
                id.id.0 & 0x8000_0000_0000_0000,
                0x8000_0000_0000_0000,
                "MidSurfaceFace id {:#018x} must have high bit set",
                id.id.0
            );
        }
        // local_index values: {0, 1}
        let mut face_indices: Vec<u32> = face_entries.iter().map(|(_, a)| a.local_index).collect();
        face_indices.sort();
        assert_eq!(face_indices, vec![0, 1]);

        // (2) One MidSurfaceEdge
        let edge_entries: Vec<_> = table
            .iter()
            .filter(|(_, a)| a.role == Role::MidSurfaceEdge)
            .collect();
        assert_eq!(edge_entries.len(), 1, "expected 1 MidSurfaceEdge entry");
        let (edge_id, edge_attr) = &edge_entries[0];
        assert_eq!(edge_attr.local_index, 0);
        assert_eq!(edge_attr.role, Role::MidSurfaceEdge);
        assert_eq!(
            edge_id.id.0 & 0x8000_0000_0000_0000,
            0x8000_0000_0000_0000,
            "MidSurfaceEdge id must have high bit set"
        );

        // (3) All IDs are distinct
        let mut all_ids: Vec<u64> = table.iter().map(|(id, _)| id.id.0).collect();
        let total = all_ids.len();
        all_ids.sort();
        all_ids.dedup();
        assert_eq!(all_ids.len(), total, "all synthetic IDs must be distinct");

        // (4) Determinism: fold into a second table yields identical id→attr pairs
        let mut table2 = TopologyAttributeTable::default();
        fold_mid_surface_attributes_into_table(&mut table2, &value);
        let mut entries1: Vec<(u64, Role, u32, String)> = table
            .iter()
            .map(|(id, a)| (id.id.0, a.role, a.local_index, a.feature_id.to_string()))
            .collect();
        let mut entries2: Vec<(u64, Role, u32, String)> = table2
            .iter()
            .map(|(id, a)| (id.id.0, a.role, a.local_index, a.feature_id.to_string()))
            .collect();
        entries1.sort_by_key(|(id, _, _, _)| *id);
        entries2.sort_by_key(|(id, _, _, _)| *id);
        assert_eq!(entries1, entries2, "fold must be deterministic");
    }

    /// A `ShellExtractionResult` with every field non-default, for the codec
    /// round-trip: signed-zero and infinite `f64`s, a negative voxel
    /// coordinate, a `u32::MAX` label sentinel, two classified regions, a
    /// face and an edge record carrying `user_label` / `mod_history` /
    /// `region_pair`, a coded labelled diagnostic with candidates, and a
    /// measured `solve_time_ms`. No NaN: the round-trip is compared by
    /// `Debug` rendering, and NaN renders equal only by accident.
    fn fully_populated_result() -> ShellExtractionResult {
        let parent = FeatureId::realization("Bracket", 0);
        let derived = FeatureId::derived_mid_surface(&parent);
        let mid_surface = MidSurfaceMesh {
            vertices: vec![[0.0, -0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.5]],
            triangles: vec![[0, 1, 2], [2, 1, 0]],
            thickness: vec![0.5, 0.25, 0.75],
        };
        let segmentation = SegmentationResult {
            regions: vec![
                RegionInfo {
                    label: 0,
                    voxels: vec![[0, 0, 0], [-1, 2, 3]],
                    mean_thickness: 0.25,
                    extent: 1.0,
                    thickness_extent_ratio: 0.25,
                    classification: RegionClassification::ShellEligible,
                },
                RegionInfo {
                    label: 1,
                    voxels: vec![[5, 5, 5]],
                    mean_thickness: 1.0,
                    extent: 0.0,
                    thickness_extent_ratio: f64::INFINITY,
                    classification: RegionClassification::MixedComponentOfBody,
                },
            ],
            vertex_labels: vec![0, 1, u32::MAX],
            triangle_labels: vec![0, u32::MAX],
        };
        let naming = MidSurfaceAttributes {
            face_records: vec![TopologyAttribute {
                feature_id: derived.clone(),
                role: Role::MidSurfaceFace,
                local_index: 7,
                user_label: Some("user-face".to_string()),
                mod_history: vec![ModEntry {
                    splitting_feature_id: parent,
                    split_index: 3,
                }],
            }],
            edges: vec![MidSurfaceEdgeRecord {
                attribute: TopologyAttribute {
                    feature_id: derived,
                    role: Role::MidSurfaceEdge,
                    local_index: 0,
                    user_label: Some("user-edge".to_string()),
                    mod_history: vec![],
                },
                region_pair: (0, 1),
            }],
        };
        let diagnostic = Diagnostic::warning("clipped mid-surface near the domain boundary")
            .with_code(DiagnosticCode::ShellBadThreshold)
            .with_label(DiagnosticLabel::new(
                SourceSpan::new(10, 25),
                "label-message",
            ))
            .with_candidates(["cand-a", "cand-b"]);
        ShellExtractionResult::new(mid_surface, segmentation, naming, 4242, vec![diagnostic])
            .expect("one thickness per vertex")
    }

    /// Rebuild `value` with the field at `path` (outermost key first) replaced
    /// by `map` of its old content, keeping every other field and each
    /// level's type name.
    fn with_field_mapped(value: &Value, path: &[&str], map: impl FnOnce(&Value) -> Value) -> Value {
        let Value::StructureInstance(data) = value else {
            panic!("with_field_mapped: not a StructureInstance: {value:?}");
        };
        let (key, rest) = path.split_first().expect("path must name a field");
        let old_field = data.fields.get(*key).expect("path segment must exist");
        let new_field = if rest.is_empty() {
            map(old_field)
        } else {
            with_field_mapped(old_field, rest, map)
        };
        let mut data = (**data).clone();
        data.fields.insert((*key).to_string(), new_field);
        Value::StructureInstance(Box::new(data))
    }

    fn with_field_replaced(value: &Value, path: &[&str], replacement: Value) -> Value {
        with_field_mapped(value, path, |_| replacement)
    }

    /// Replace the field at `path` in the encoding of `fully_populated_result()`.
    fn encoded_fixture_with(path: &[&str], replacement: Value) -> Value {
        with_field_replaced(
            &shell_extraction_result_to_value(&fully_populated_result()),
            path,
            replacement,
        )
    }

    /// `list` with its element at `index` replaced by `map` of the old element.
    fn with_item_mapped(list: &Value, index: usize, map: impl FnOnce(&Value) -> Value) -> Value {
        let Value::List(items) = list else {
            panic!("with_item_mapped: not a List: {list:?}");
        };
        let mut items = items.clone();
        items[index] = map(&items[index]);
        Value::List(items)
    }

    /// Rebuild `value` without the field at `path` (outermost key first).
    fn with_field_removed(value: &Value, path: &[&str]) -> Value {
        let (key, parent) = path.split_last().expect("path must name a field");
        let without_key = |record: &Value| {
            let Value::StructureInstance(data) = record else {
                panic!("with_field_removed: not a StructureInstance: {record:?}");
            };
            let mut data = (**data).clone();
            data.fields.remove(&key.to_string());
            Value::StructureInstance(Box::new(data))
        };
        if parent.is_empty() {
            without_key(value)
        } else {
            with_field_mapped(value, parent, without_key)
        }
    }

    /// Why `value` does not decode as a `ShellExtractionResult`.
    fn decode_failure(value: &Value) -> ShellValueDecodeError {
        ShellExtractionResult::from_value(value).expect_err("the Value must not decode")
    }

    /// Assert that decoding `value` fails at `location`, with a `Problem`
    /// matching the pattern: the rule under test rejected it, not some other.
    macro_rules! assert_decode_fails_with {
        ($value:expr, $location:literal, $problem:pat $(if $guard:expr)?) => {{
            let error = decode_failure($value);
            assert_eq!(error.location(), $location, "{error}");
            assert!(
                matches!(&error.problem, $problem $(if $guard)?),
                "wrong problem: {error}",
            );
        }};
    }

    /// The codec contract: `decode(encode(r))` reproduces `r` for a result
    /// with every field populated. `ShellExtractionResult` and `Diagnostic`
    /// have no `PartialEq`, so whole-result equality is the equality of the
    /// two `Debug` renderings, which cover every nested field.
    #[test]
    fn decode_of_encode_equals_a_fully_populated_result() {
        let result = fully_populated_result();

        let decoded = value_to_shell_extraction_result(&shell_extraction_result_to_value(&result))
            .expect("the encoding of a result decodes");

        assert_eq!(format!("{decoded:#?}"), format!("{result:#?}"));
    }

    /// An index outside `u32` is a decode failure, not a wrapped index.
    #[test]
    fn decode_rejects_a_negative_triangle_index() {
        let triangles = Value::List(vec![Value::List(vec![
            Value::Int(-1),
            Value::Int(1),
            Value::Int(2),
        ])]);

        let value = encoded_fixture_with(&["mid_surface", "triangles"], triangles);

        assert_decode_fails_with!(
            &value,
            "mid_surface.triangles[0][0]",
            Problem::OutOfRange {
                expected: "u32",
                found: -1
            }
        );
        assert!(value_to_shell_extraction_result(&value).is_none());
    }

    #[test]
    fn decode_rejects_an_integer_above_u32_max() {
        let past_u32 = Value::List(vec![Value::Int(i64::from(u32::MAX) + 1)]);

        let value = encoded_fixture_with(&["segmentation", "triangle_labels"], past_u32);

        assert_decode_fails_with!(
            &value,
            "segmentation.triangle_labels[0]",
            Problem::OutOfRange {
                expected: "u32",
                found: 4_294_967_296
            }
        );
    }

    /// The type name is checked at every nesting level, not only the outer one.
    #[test]
    fn decode_rejects_a_nested_structure_of_the_wrong_type() {
        let encoded = shell_extraction_result_to_value(&fully_populated_result());
        let Value::StructureInstance(outer) = &encoded else {
            panic!("the encoding is a StructureInstance");
        };
        let Some(Value::StructureInstance(mid_surface)) = outer.fields.get("mid_surface") else {
            panic!("the encoding carries a mid_surface structure");
        };
        let retyped = si("NotAMidSurface", mid_surface.fields.clone());

        let value = with_field_replaced(&encoded, &["mid_surface"], retyped);

        assert_decode_fails_with!(
            &value,
            "mid_surface",
            Problem::WrongKind { expected: "MidSurfaceMesh", found } if found == "NotAMidSurface"
        );
    }

    /// A vertex is exactly three coordinates.
    #[test]
    fn decode_rejects_a_vertex_row_of_the_wrong_arity() {
        let row = |coords: &[f64]| Value::List(coords.iter().copied().map(Value::Real).collect());
        let vertices = Value::List(vec![
            row(&[0.0, 0.0]),
            row(&[1.0, 0.0, 0.0]),
            row(&[0.0, 1.0, 0.5]),
        ]);

        let value = encoded_fixture_with(&["mid_surface", "vertices"], vertices);

        assert_decode_fails_with!(
            &value,
            "mid_surface.vertices[0]",
            Problem::WrongArity {
                expected: 3,
                found: 2
            }
        );
    }

    /// A row with several bad elements reports the first one, by index.
    #[test]
    fn decode_reports_the_first_bad_element_of_a_row() {
        let int = Value::Int(0);
        let vertices = Value::List(vec![Value::List(vec![
            int.clone(),
            Value::Real(0.0),
            int.clone(),
        ])]);

        let value = encoded_fixture_with(&["mid_surface", "vertices"], vertices);

        assert_decode_fails_with!(
            &value,
            "mid_surface.vertices[0][0]",
            Problem::WrongKind { expected: "Real", found } if found == int.kind_name()
        );
    }

    #[test]
    fn decode_rejects_a_missing_field() {
        let encoded = shell_extraction_result_to_value(&fully_populated_result());

        let value = with_field_removed(&encoded, &["mid_surface", "thickness"]);

        assert_decode_fails_with!(&value, "mid_surface.thickness", Problem::Missing);
    }

    /// `face_count` and `edge_count` must state the length of their list.
    #[test]
    fn decode_rejects_a_count_that_differs_from_its_list() {
        let face_count = encoded_fixture_with(&["naming", "face_count"], Value::Int(5));
        assert_decode_fails_with!(
            &face_count,
            "naming.face_count",
            Problem::CountMismatch {
                stated: 5,
                actual: 1
            }
        );

        let edge_count = encoded_fixture_with(&["naming", "edge_count"], Value::Int(0));
        assert_decode_fails_with!(
            &edge_count,
            "naming.edge_count",
            Problem::CountMismatch {
                stated: 0,
                actual: 1
            }
        );
    }

    #[test]
    fn decode_rejects_an_unknown_diagnostic_code() {
        let unknown_code = Value::Option(Some(Box::new(enum_value(
            ty::DIAGNOSTIC_CODE,
            "NoSuchDiagnosticCode",
        ))));
        let encoded = shell_extraction_result_to_value(&fully_populated_result());

        let value = with_field_mapped(&encoded, &["diagnostics"], |diagnostics| {
            with_item_mapped(diagnostics, 0, |diagnostic| {
                with_field_replaced(diagnostic, &["code"], unknown_code)
            })
        });

        assert_decode_fails_with!(
            &value,
            "diagnostics[0].code",
            Problem::UnknownName { kind: "DiagnosticCode", name } if name == "NoSuchDiagnosticCode"
        );
    }

    /// The failure names the root, and the message has no empty location.
    #[test]
    fn decode_rejects_a_value_that_is_not_a_result() {
        assert!(value_to_shell_extraction_result(&Value::Undef).is_none());

        let error = decode_failure(&Value::Undef);

        assert_eq!(error.location(), "<result>");
        assert!(
            matches!(
                &error.problem,
                Problem::WrongKind {
                    expected: "ShellExtractionResult",
                    ..
                }
            ),
            "wrong problem: {error}"
        );
        assert!(error.to_string().starts_with("<result>: "), "{error}");
    }

    /// Every variant the codec admits encodes under a name of its own and reads
    /// back as itself, so a variant missing from, or mistyped in, the codec's
    /// name table fails here.
    fn assert_every_variant_round_trips<T>(variants: &[T])
    where
        T: ValueCodec + Copy + PartialEq + fmt::Debug,
    {
        for &variant in variants {
            let decoded = T::from_value(&variant.to_value()).expect("a variant decodes");
            assert_eq!(decoded, variant);
        }
        let encodings: std::collections::HashSet<String> = variants
            .iter()
            .map(|variant| format!("{:?}", variant.to_value()))
            .collect();
        assert_eq!(encodings.len(), variants.len(), "two variants share a name");
    }

    #[test]
    fn every_region_classification_round_trips() {
        assert_every_variant_round_trips(REGION_CLASSIFICATIONS);
    }

    #[test]
    fn every_severity_round_trips() {
        assert_every_variant_round_trips(SEVERITIES);
    }

    /// Past `i64::MAX` a `u64` cannot be a `Value::Int`: encode saturates (and
    /// logs) instead of panicking.
    #[test]
    fn an_integer_past_i64_max_saturates_rather_than_panicking() {
        assert_eq!(u64::MAX.to_value(), Value::Int(i64::MAX));
        assert_eq!(7_u64.to_value(), Value::Int(7));
    }

    /// Build a complete `ShellExtractionResult` `Value` (1 triangle / 3 verts /
    /// 3 thickness; segmentation labels; naming: face_records[0] and
    /// edges[0]) whose `feature_id` fields are
    /// `Value::Feature(FeatureId::derived_mid_surface(&FeatureId::realization("c", 0)))`.
    ///
    /// Used by [`consumers_read_value_feature_feature_id`] to verify that both
    /// consumers correctly read a structured `Value::Feature` `feature_id` and
    /// carry it through without any `Display`/`FromStr` conversion (PRD C3).
    fn make_full_result_value_feature() -> Value {
        let feature_id = FeatureId::derived_mid_surface(&FeatureId::realization("c", 0));
        let mid_surface = MidSurfaceMesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
            thickness: vec![0.5, 0.5, 0.5],
        };
        let segmentation = SegmentationResult {
            regions: vec![],
            vertex_labels: vec![0, 0, 0],
            triangle_labels: vec![0],
        };
        let attribute = |role| mid_surface_attribute(feature_id.clone(), role, 0);
        let naming = MidSurfaceAttributes {
            face_records: vec![attribute(Role::MidSurfaceFace)],
            edges: vec![MidSurfaceEdgeRecord {
                attribute: attribute(Role::MidSurfaceEdge),
                region_pair: (0, 0),
            }],
        };
        let result = ShellExtractionResult::new(mid_surface, segmentation, naming, 0, vec![])
            .expect("one thickness per vertex");
        shell_extraction_result_to_value(&result)
    }

    /// The table holds exactly what the result carries, whole attributes
    /// included: a face record's `user_label` and `mod_history` are not
    /// reset to the producer defaults.
    #[test]
    fn fold_records_each_naming_record_of_the_result_verbatim() {
        let result = fully_populated_result();
        let mut table = TopologyAttributeTable::default();

        fold_mid_surface_attributes_into_table(
            &mut table,
            &shell_extraction_result_to_value(&result),
        );

        let recorded = |role: Role| -> Vec<TopologyAttribute> {
            table
                .iter()
                .filter(|(_, attribute)| attribute.role == role)
                .map(|(_, attribute)| attribute.clone())
                .collect()
        };
        let edge_attributes: Vec<TopologyAttribute> = result
            .naming
            .edges
            .iter()
            .map(|edge| edge.attribute.clone())
            .collect();
        assert_eq!(recorded(Role::MidSurfaceFace), result.naming.face_records);
        assert_eq!(recorded(Role::MidSurfaceEdge), edge_attributes);
    }

    /// A `Value` the codec rejects folds nothing, even where its naming
    /// section is intact.
    #[test]
    fn fold_records_nothing_for_a_value_the_codec_rejects() {
        let unknown_classification = enum_value(ty::REGION_CLASSIFICATION, "NoSuchClassification");
        let rejected = with_field_mapped(
            &shell_extraction_result_to_value(&fully_populated_result()),
            &["segmentation", "regions"],
            |regions| {
                with_item_mapped(regions, 0, |region| {
                    with_field_replaced(region, &["classification"], unknown_classification)
                })
            },
        );
        let mut table = TopologyAttributeTable::default();

        fold_mid_surface_attributes_into_table(&mut table, &rejected);

        assert!(value_to_shell_extraction_result(&rejected).is_none());
        assert!(table.is_empty(), "folded {} entries", table.len());
    }

    /// Both consumers must accept a structured `Value::Feature` `feature_id`
    /// and carry it through without any `Display`/`FromStr` round-trip (PRD C3).
    ///
    /// Verifies: (a) `value_to_shell_extraction_result` returns `Some` and the
    /// reconstructed `FeatureId` compares equal via structural `==`; (b)
    /// `fold_mid_surface_attributes_into_table` populates ≥1 `MidSurfaceFace`
    /// entry whose `feature_id` equals the expected structured id.
    #[test]
    fn consumers_read_value_feature_feature_id() {
        let expected_fid =
            FeatureId::derived_mid_surface(&FeatureId::realization("c", 0));
        let v = make_full_result_value_feature();

        // (a) value_to_shell_extraction_result must return Some and carry the
        //     structured FeatureId (structural == rather than .to_string() compare).
        let reconstructed = value_to_shell_extraction_result(&v).expect(
            "value_to_shell_extraction_result must return Some for a Value::Feature feature_id",
        );
        assert_eq!(
            reconstructed.naming.face_records[0].feature_id,
            expected_fid,
            "face_records[0].feature_id must round-trip as a structured FeatureId"
        );
        assert_eq!(
            reconstructed.naming.edges[0].attribute.feature_id,
            expected_fid,
            "edges[0].attribute.feature_id must round-trip as a structured FeatureId"
        );

        // (b) fold_mid_surface_attributes_into_table must populate ≥1 MidSurfaceFace
        //     entry whose feature_id == expected_fid (structural ==).
        let mut table = TopologyAttributeTable::default();
        fold_mid_surface_attributes_into_table(&mut table, &v);
        let face_entries: Vec<_> = table
            .iter()
            .filter(|(_, a)| a.role == Role::MidSurfaceFace)
            .collect();
        assert!(
            !face_entries.is_empty(),
            "fold must populate ≥1 MidSurfaceFace entry when feature_id is Value::Feature"
        );
        assert_eq!(
            face_entries[0].1.feature_id,
            expected_fid,
            "fold MidSurfaceFace entry must carry the structured FeatureId"
        );
    }

    /// Verify synthetic_mid_surface_handle_id packs correctly:
    /// high bit set, role bit correct, local_index in low 32 bits.
    #[test]
    fn synthetic_handle_id_packs_bits_correctly() {
        let id_face = synthetic_mid_surface_handle_id("feat/mid_surface", false, 3);
        let id_edge = synthetic_mid_surface_handle_id("feat/mid_surface", true, 3);

        // High bit set
        assert_eq!(id_face.0 >> 63, 1, "high bit must be 1 (synthetic)");
        assert_eq!(id_edge.0 >> 63, 1);

        // Role bit (bit 32): face=0, edge=1
        assert_eq!((id_face.0 >> 32) & 1, 0, "face role bit must be 0");
        assert_eq!((id_edge.0 >> 32) & 1, 1, "edge role bit must be 1");

        // local_index in low 32 bits
        assert_eq!(id_face.0 & 0xFFFF_FFFF, 3);
        assert_eq!(id_edge.0 & 0xFFFF_FFFF, 3);

        // Face and edge with same feature_id/local_index are distinct
        assert_ne!(id_face.0, id_edge.0);

        // Different feature_ids produce different IDs
        let id_other = synthetic_mid_surface_handle_id("other/mid_surface", false, 3);
        assert_ne!(id_face.0, id_other.0);
    }

    /// An author-set `shell_voxel_size` reaches the medial distance tolerance
    /// in metres; `none` leaves the extractor's own medial options.
    #[test]
    fn a_pinned_voxel_size_sets_the_medial_distance_tolerance() {
        use reify_core::DimensionVector;
        use reify_test_support::stdlib_defaults::{stdlib_default_instance, with_fields};
        let options_with_voxel_size = |voxel_size: Value| {
            with_fields(
                stdlib_default_instance("ElasticOptions"),
                &[("shell_voxel_size", voxel_size)],
            )
        };
        let medial_options = |options: Value| {
            parse_elastic_options_from_value(&options)
                .expect("the options decode")
                .0
        };

        let pinned = options_with_voxel_size(Value::Option(Some(Box::new(Value::Scalar {
            si_value: 0.002,
            dimension: DimensionVector::LENGTH,
        }))));
        assert_eq!(medial_options(pinned).distance_tolerance, 0.002);

        let unpinned = options_with_voxel_size(Value::Option(None));
        assert_eq!(medial_options(unpinned), MedialOptions::default());
    }
}
