//! Mesh export: the export-format vocabulary, the export-options surface and
//! the STL and 3MF writers.

use strum::IntoEnumIterator;

use super::error::{ExportError, KernelFault};
use super::mesh::{Mesh, compute_facet_normal, mesh_vertex};

/// Export formats for geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub enum ExportFormat {
    Step,
    Stl,
    Obj,
    ThreeMF,
}

impl ExportFormat {
    /// This format's lowercase spellings, canonical first. Whether a kernel
    /// can WRITE the format is not this vocabulary's concern.
    fn spellings(self) -> &'static [&'static str] {
        match self {
            ExportFormat::Step => &["step", "stp"],
            ExportFormat::Stl => &["stl"],
            ExportFormat::Obj => &["obj"],
            ExportFormat::ThreeMF => &["3mf"],
        }
    }

    /// The format a spelling names, by exact match; spellings are lowercase.
    pub fn from_spelling(spelling: &str) -> Option<Self> {
        Self::iter().find(|f| f.spellings().contains(&spelling))
    }

    /// Every spelling, in declaration order, each format's canonical one first.
    pub fn all_spellings() -> impl Iterator<Item = &'static str> {
        Self::iter().flat_map(|f| f.spellings().iter().copied())
    }
}

/// Kernel-neutral STEP application protocol (schema) for STEP export.
///
/// Mirrors the DSL `STEPVersion` enum (`stdlib/io.ri`): a declared
/// `STEPOutput.version` selects which STEP schema the writer emits. This
/// type is kernel-agnostic — `as_str()` yields the DSL variant names
/// (`"AP203"` / `"AP214"` / `"AP242"`), NOT any kernel-private token. The
/// OCCT-specific `write.step.schema` token mapping (AP214→`AP214DIS`,
/// AP242→`AP242DIS`) and the honest AP242→AP214 degradation live next to
/// the kernel that owns them, in `occt_wrapper.cpp` — never here, so the
/// IR crate stays free of OCCT implementation details.
///
/// The default is [`StepSchema::Ap214`], matching `STEPOutput.version`'s
/// DSL default, so an absent `version` writes the canonical AP214
/// `AUTOMOTIVE_DESIGN` schema. The OCCT writer pins this to the `AP214DIS`
/// token explicitly on every call — including the default path, for
/// per-call determinism (see `occt_wrapper.cpp`) — rather than inheriting
/// OCCT's compiled-in default (`AP214CD`, the first-registered enum value).
/// The FILE_SCHEMA *name* (`AUTOMOTIVE_DESIGN`) is unchanged, but its
/// version identifier is now deterministic rather than build-dependent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StepSchema {
    /// AP203 — Configuration Controlled 3D Design (OCCT EXPRESS schema
    /// `CONFIG_CONTROL_DESIGN`).
    Ap203,
    /// AP214 — Automotive Design (OCCT EXPRESS schema `AUTOMOTIVE_DESIGN`).
    /// The default schema.
    #[default]
    Ap214,
    /// AP242 — Managed Model-Based 3D Engineering. Best-effort: the OCCT
    /// writer requests it and, if the linked build rejects it, degrades to
    /// AP214 while raising [`ExportWarning::StepAp242Fallback`].
    Ap242,
}

impl StepSchema {
    /// The kernel-neutral string for this schema — the DSL `STEPVersion`
    /// variant name (`"AP203"` / `"AP214"` / `"AP242"`). This is NOT the
    /// OCCT `write.step.schema` token; the kernel maps it to its own token.
    pub fn as_str(&self) -> &'static str {
        match self {
            StepSchema::Ap203 => "AP203",
            StepSchema::Ap214 => "AP214",
            StepSchema::Ap242 => "AP242",
        }
    }
}

/// Per-export options threaded into [`GeometryKernel::export_with_options`].
///
/// Kept as a struct (rather than individual args) so future per-export knobs
/// can be added without churning the trait signature.
///
/// [`GeometryKernel::export_with_options`]: crate::geometry::GeometryKernel::export_with_options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExportOptions {
    /// The STEP application protocol to write. Ignored by non-STEP exports.
    pub step_schema: StepSchema,
    /// Per-body sRGB color for 3MF export. When `Some`, write_3mf emits a
    /// `<basematerials>` resource. Ignored by non-3MF formats.
    pub color: Option<crate::color::Rgb8>,
    /// Include material data in 3MF output (drives `W_3MF_NO_MATERIALS` when
    /// `color` is `None`). Ignored by non-3MF formats. Default: `false`.
    pub include_materials: bool,
    /// Include per-vertex color data in 3MF output (drives `W_3MF_NO_MATERIALS`
    /// when `color` is `None`). Ignored by non-3MF formats. Default: `false`.
    pub include_colors: bool,
}

/// A kernel-neutral, non-fatal warning raised during export.
///
/// The kernel layer raises these; the reify-eval driver translates them into
/// user-facing diagnostics. Keeping warnings neutral keeps the kernel free of
/// any dependency on reify-eval's `Diagnostic` type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportWarning {
    /// AP242 was requested but the linked kernel rejected it; the export
    /// degraded to AP214 (honest degradation, not a silent lie).
    StepAp242Fallback,
    /// 3MF export: `include_materials` or `include_colors` was requested but
    /// no `color` was supplied — geometry was written; materials were omitted.
    /// Maps to the `W_3MF_NO_MATERIALS` diagnostic code in the build driver.
    ThreeMfNoMaterials,
}

// ── STL serializers ──────────────────────────────────────────────────────────

/// Millimetres per metre — the single metre→millimetre conversion point for
/// the 3MF and STL writers.
///
/// **Export length regime.** Reify model space is SI METRES. Reify's export
/// formats emit MILLIMETRES, the CAD/3MF/STL interop default, so that the unit
/// a file DECLARES — or, where the format carries no unit field, the unit its
/// consumers universally ASSUME — and the coordinates it CARRIES agree.
/// [`write_3mf`] declares `unit="millimeter"`, so it applies this factor at the
/// vertex-emit site; [`write_stl_binary`] / [`write_stl_ascii`] apply it at
/// theirs against STL's de-facto millimetre convention; the STEP writer makes
/// the same promise through OCCT's per-model length units (see `export_step` in
/// `reify-kernel-occt`'s `occt_wrapper.cpp`).
///
/// **Why this is `f32` and not `f64`.** [`Mesh::vertices`] is `Vec<f32>`, and
/// the scaling is deliberately done in the source precision. Promoting to f64
/// first (`f64::from(v) * 1000.0`) is exact — a 24-bit significand times
/// `1000 = 2^3·125` needs 31 bits — but exactness here is a MISFEATURE: it
/// preserves, and then prints, all 17 digits of the f32 input's binary
/// representation error. Multiplying in f32 instead re-rounds onto the f32
/// grid at the millimetre magnitude, whose ulp (1.9e-6 at 30) is COARSER than
/// the scaled input's deviation from the round decimal (6.7e-7 at 30), so the
/// product lands back exactly on the decimal the author wrote. Measured, with
/// `{}` (shortest round-trip) formatting:
///
/// | input (m) | `v * MM_PER_METRE_F32` | `f64::from(v) * 1000.0` |
/// |---|---|---|
/// | `0.030`  | `30`   | `29.999999329447746` |
/// | `0.0335` | `33.5` | `33.50000083446503`  |
/// | `0.1`    | `100`  | `100.00000149011612` |
///
/// The f32 route is therefore the one that emits round, diffable coordinates
/// and keeps every value exactly f32-round-trippable (the mesh's own
/// precision); the f64 route emits false precision, and in the measured cases
/// above it grows each coordinate literal from 2 to 18 characters.
///
/// The accuracy given up is bounded by 2^-23 relative — the input's own
/// ≤2^-24 plus one re-rounding of ≤2^-24 — so it is within a FACTOR OF TWO of
/// the precision the `Vec<f32>` buffer already has, and cannot meaningfully
/// degrade data that is f32 to begin with. Worst case on a 30 mm part is
/// ~3.6e-6 mm, i.e. nanometres.
const MM_PER_METRE_F32: f32 = 1000.0;

/// Fetch the three vertex positions for a triangle index chunk.
///
/// Returns `(v0, v1, v2)` as `[f32; 3]` positions, or `Err(InvalidData)`
/// if any index is out of bounds.  Shared by `write_stl_binary` and
/// `write_stl_ascii` to avoid duplicating the vertex-lookup and error
/// construction in each serializer.
fn triangle_verts(
    vertices: &[f32],
    chunk: &[u32],
) -> std::io::Result<([f32; 3], [f32; 3], [f32; 3])> {
    use std::io::{Error, ErrorKind};
    let i0 = chunk[0];
    let i1 = chunk[1];
    let i2 = chunk[2];
    let v0 = mesh_vertex(vertices, i0)
        .ok_or_else(|| Error::new(ErrorKind::InvalidData, format!("vertex index {i0} out of bounds")))?;
    let v1 = mesh_vertex(vertices, i1)
        .ok_or_else(|| Error::new(ErrorKind::InvalidData, format!("vertex index {i1} out of bounds")))?;
    let v2 = mesh_vertex(vertices, i2)
        .ok_or_else(|| Error::new(ErrorKind::InvalidData, format!("vertex index {i2} out of bounds")))?;
    Ok((v0, v1, v2))
}

/// Every mesh artifact must carry at least one triangle. The writers below stay
/// total, so a kernel runs this before writing, refusing a mesh with none.
pub fn require_triangles_for_export(mesh: &Mesh, format: ExportFormat) -> Result<(), ExportError> {
    if mesh.indices.is_empty() {
        return Err(ExportError::Kernel(KernelFault::ContractViolation {
            detail: format!(
                "shape to export tessellated to zero triangles, so the {format:?} file \
                 would carry no geometry"
            ),
        }));
    }
    Ok(())
}

/// Write a mesh to the STL binary format.
///
/// **Units:** takes a [`Mesh`] whose vertices are SI METRES (reify model space)
/// and emits MILLIMETRES, converting the coordinates by [`MM_PER_METRE_F32`] as
/// it writes them. STL carries no unit field, so there is no declaration to
/// keep honest — but every STL consumer (PrusaSlicer, Cura, every mesh viewer)
/// reads the coordinates as millimetres, so that de-facto convention IS the
/// promise this writer makes, and a 0.030 m cube is written as 30 mm. Scaling
/// here — at the site that makes the promise — rather than in the callers is
/// what makes the promise un-bypassable: no caller can obtain a 1000×-shrunk
/// file, and callers must NOT pre-scale (doing so is 1,000,000×).
///
/// **Format** (LITTLE-ENDIAN):
/// - 80-byte header (fixed ASCII label, NOT starting with "solid")
/// - `u32`: number of triangles (`indices.len() / 3`)
/// - Per triangle (50 bytes): 3×f32 facet normal + 3×(3×f32) vertices + `u16` attribute count 0
///
/// Facet normals are computed geometrically from the edge cross-product.
/// `mesh.normals` is intentionally ignored: it is per-vertex and optional;
/// ManifoldKernel meshes always carry `None`.
///
/// Returns `Err(io::Error(InvalidData))` if `indices.len()` is not a multiple
/// of 3 (non-triangular index buffer) or if any triangle index is out of bounds.
/// Returns an 84-byte (zero-triangle) file for an empty mesh — no panic.
///
/// **Buffering:** each triangle is packed into a single 50-byte stack buffer
/// and emitted with one `write_all`.  For very large meshes over an unbuffered
/// sink, wrapping the writer in `BufWriter` before calling this function is
/// recommended.
pub fn write_stl_binary(
    mesh: &Mesh,
    writer: &mut dyn std::io::Write,
) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};

    // Reject malformed meshes with a non-triangular index buffer up front
    // rather than silently dropping trailing indices via chunks_exact.
    if !mesh.indices.len().is_multiple_of(3) {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!(
                "index buffer length {} is not a multiple of 3",
                mesh.indices.len()
            ),
        ));
    }

    // 80-byte header — deliberately does NOT start with "solid" to avoid
    // misclassification by naive ascii/binary discriminators.
    let mut header = [0u8; 80];
    let label = b"Reify binary STL";
    let copy_len = label.len().min(80);
    header[..copy_len].copy_from_slice(&label[..copy_len]);
    writer.write_all(&header)?;

    // Triangle count
    let tri_count = (mesh.indices.len() / 3) as u32;
    writer.write_all(&tri_count.to_le_bytes())?;

    // Per-triangle body: pack all 50 bytes into a stack buffer and write_all
    // once per triangle, avoiding one tiny syscall per field for unbuffered sinks.
    for chunk in mesh.indices.chunks_exact(3) {
        let (v0, v1, v2) = triangle_verts(&mesh.vertices, chunk)?;
        // Computed from the UNSCALED verts on purpose. The normal is a
        // dimensionless unit direction, invariant under the uniform positive
        // metre→millimetre scale (see [`Mesh`]), so scaling first would change
        // nothing but the arithmetic — while magnifying the cross product by
        // 1e6 and risking an f32 overflow on large meshes. Normalising the
        // unscaled cross product keeps these bytes bit-identical.
        let n = compute_facet_normal(v0, v1, v2);

        // Pack: 3×f32 normal + 3×(3×f32) vertices = 48 bytes, then 2-byte attr count.
        let mut tri = [0u8; 50];
        let mut off = 0usize;
        for &c in n.iter() {
            tri[off..off + 4].copy_from_slice(&c.to_le_bytes());
            off += 4;
        }
        // Vertices convert SI metres → millimetres AT THE EMIT SITE — no `Mesh`
        // clone, no extra allocation, exactly as `write_3mf` does. Multiply in
        // f32, NOT via an `f64::from(v) * 1000.0` promotion: the f32
        // re-rounding is what lands `0.030 m` back on `30` instead of
        // `29.999999329447746`. That is measured on `MM_PER_METRE_F32` — do not
        // "fix" it to f64 without re-reading it.
        for &c in v0.iter().chain(v1.iter()).chain(v2.iter()) {
            tri[off..off + 4].copy_from_slice(&(c * MM_PER_METRE_F32).to_le_bytes());
            off += 4;
        }
        // tri[48..50] = attribute byte count 0 (already zero-initialized)
        writer.write_all(&tri)?;
    }

    Ok(())
}

/// Write a mesh to the STL ASCII format.
///
/// **Units:** as with [`write_stl_binary`], takes a [`Mesh`] whose vertices are
/// SI METRES (reify model space) and emits MILLIMETRES, converting by
/// [`MM_PER_METRE_F32`] as it writes them. STL carries no unit field, so there
/// is no declaration to keep honest — but its consumers universally read
/// millimetres, so that de-facto convention IS the promise, and scaling here
/// rather than in the callers makes it un-bypassable. Callers must NOT
/// pre-scale.
///
/// Emits `solid reify\n … endsolid reify\n`.  Each triangle produces a
/// `facet normal …` / `outer loop` / 3× `vertex …` / `endloop` / `endfacet`
/// block.  Facet normals are computed geometrically (same as `write_stl_binary`).
///
/// Returns `Err(io::Error(InvalidData))` if `indices.len()` is not a multiple
/// of 3 (non-triangular index buffer) or if any triangle index is out of bounds.
///
/// **Buffering:** a String buffer is reused across triangles (no per-triangle
/// heap allocation) and each triangle's block is emitted with a single
/// `write_all`.  For very large meshes over an unbuffered sink, wrapping the
/// writer in `BufWriter` before calling is recommended.
// G-allow: library API: STL ASCII serializer; no CLI/GUI consumer wired yet
pub fn write_stl_ascii(
    mesh: &Mesh,
    writer: &mut dyn std::io::Write,
) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    use std::fmt::Write as _;

    // Reject malformed meshes with a non-triangular index buffer up front.
    if !mesh.indices.len().is_multiple_of(3) {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!(
                "index buffer length {} is not a multiple of 3",
                mesh.indices.len()
            ),
        ));
    }

    writer.write_all(b"solid reify\n")?;

    // Reuse a String buffer to avoid a heap allocation per triangle.
    // String::write_fmt (used by write!) is infallible — it always returns Ok(()).
    let mut line_buf = String::with_capacity(200);
    for chunk in mesh.indices.chunks_exact(3) {
        let (v0, v1, v2) = triangle_verts(&mesh.vertices, chunk)?;
        // Normal from the UNSCALED verts, identically to `write_stl_binary`:
        // it is a dimensionless unit direction, invariant under the uniform
        // positive metre→millimetre scale, so this text stays byte-unchanged.
        let n = compute_facet_normal(v0, v1, v2);
        line_buf.clear();
        // Vertices convert SI metres → millimetres in the same single `write!`
        // — no second format call and no extra allocation, so the reused-String
        // / one-`write_all`-per-triangle buffering contract above survives.
        // Multiply in f32; see `MM_PER_METRE_F32` for why not via f64.
        let _ = write!(
            line_buf,
            "  facet normal {nx} {ny} {nz}\n    outer loop\n      vertex {x0} {y0} {z0}\n      vertex {x1} {y1} {z1}\n      vertex {x2} {y2} {z2}\n    endloop\n  endfacet\n",
            nx = n[0], ny = n[1], nz = n[2],
            x0 = v0[0] * MM_PER_METRE_F32, y0 = v0[1] * MM_PER_METRE_F32, z0 = v0[2] * MM_PER_METRE_F32,
            x1 = v1[0] * MM_PER_METRE_F32, y1 = v1[1] * MM_PER_METRE_F32, z1 = v1[2] * MM_PER_METRE_F32,
            x2 = v2[0] * MM_PER_METRE_F32, y2 = v2[1] * MM_PER_METRE_F32, z2 = v2[2] * MM_PER_METRE_F32,
        );
        writer.write_all(line_buf.as_bytes())?;
    }

    writer.write_all(b"endsolid reify\n")?;
    Ok(())
}

// ── 3MF serializer ───────────────────────────────────────────────────────────

/// Options for [`write_3mf`].
///
/// **Kernel wiring status (δ):** `color: Some(Rgb8)` causes `write_3mf` to emit
/// a `<basematerials>` resource and wire the `<object>` tag's `pid`/`pindex`
/// attributes, suppressing `W_3MF_NO_MATERIALS`. `None` (the `Default`) keeps
/// geometry-only output byte-identical to pre-δ for all existing callers.
#[derive(Debug, Clone, Default)]
pub struct ThreeMfOptions {
    /// Per-body sRGB color. When `Some`, write_3mf emits a `<basematerials>`
    /// resource and suppresses `W_3MF_NO_MATERIALS`. When `None` (default),
    /// the output is geometry-only (pre-δ byte-identical).
    pub color: Option<crate::color::Rgb8>,
    /// Embed per-body material data in the output (emits `W_3MF_NO_MATERIALS`
    /// when `color` is `None`).
    pub include_materials: bool,
    /// Embed per-vertex color data in the output (emits `W_3MF_NO_MATERIALS`
    /// when `color` is `None`).
    pub include_colors: bool,
}

/// Warnings returned by [`write_3mf`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreeMfWarning {
    /// `include_materials` or `include_colors` was requested but no
    /// material/color data is present in the mesh — geometry is still
    /// written; materials are omitted.  Per PRD §4.2 this is an
    /// "honest no-op with warning", NOT a silent ignore.
    NoMaterials,
}

impl ThreeMfWarning {
    /// Machine-stable warning code string.
    pub fn code(&self) -> &'static str {
        match self {
            ThreeMfWarning::NoMaterials => "W_3MF_NO_MATERIALS",
        }
    }
}

/// Write `mesh` to the 3MF format (OPC ZIP package).
///
/// **Units:** takes a `Mesh` whose vertices are SI METRES (reify model space)
/// and emits a package declaring `unit="millimeter"`, converting the
/// coordinates by [`MM_PER_METRE_F32`] as it writes them. The declaration and
/// the payload therefore agree: a 0.030 m cube is written as 30 mm and reads
/// back as 30 mm in any 3MF consumer. Scaling here — at the site that makes
/// the `unit=` promise — rather than in the callers is what makes the promise
/// un-bypassable: no caller can obtain a mislabelled package.
///
/// Produces a valid 3MF/OPC ZIP holding three parts:
///
/// - `[Content_Types].xml` — OPC content-type declarations
/// - `_rels/.rels` — OPC relationship pointing to the 3D model start-part
/// - `3D/3dmodel.model` — 3MF core model XML
///   (`<model>/<resources>/<object>/<mesh>/<vertices>/<triangles>`)
///
/// **Compression:** all parts use `Stored` (no compression), so the model XML
/// bytes appear literally inside the archive.  Downstream tests can
/// substring-count `<triangle ` / `3D/3dmodel.model` on raw bytes without a
/// zip reader.
///
/// **Determinism:** all ZIP entries carry a pinned DOS-epoch timestamp
/// (1980-01-01 00:00:00 via [`zip::DateTime::default()`]).  Two calls on the
/// same `Mesh` with the same `ThreeMfOptions` are byte-identical.
///
/// Returns `Err(io::Error(InvalidData))` if `indices.len()` is not a
/// multiple of 3, if `vertices.len()` is not a multiple of 3, or if any
/// triangle index is out of bounds.
/// Returns [`ThreeMfWarning::NoMaterials`] when either `include_materials` or
/// `include_colors` is set (geometry is still written).
///
/// **NaN/Inf coordinates:** non-finite `f32` values stay non-finite through
/// the metre→millimetre multiply and are written as-is via `{}` formatting
/// (matching `write_stl_ascii` behavior).  3MF consumers that require
/// IEEE-finite coordinates will reject such packages.
pub fn write_3mf(
    mesh: &Mesh,
    opts: ThreeMfOptions,
    writer: &mut dyn std::io::Write,
) -> std::io::Result<Vec<ThreeMfWarning>> {
    use std::io::{Cursor, Error, ErrorKind, Write as _};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    // Reject malformed meshes with a non-triangular index buffer up front.
    if !mesh.indices.len().is_multiple_of(3) {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!(
                "index buffer length {} is not a multiple of 3",
                mesh.indices.len()
            ),
        ));
    }
    // Mirror the index check: a partial vertex triple would be silently
    // truncated by `len() / 3`, producing a mesh with a dropped float.
    // Reject it symmetrically so both buffers fail loudly on malformed input.
    if !mesh.vertices.len().is_multiple_of(3) {
        return Err(Error::new(
            ErrorKind::InvalidData,
            format!(
                "vertex buffer length {} is not a multiple of 3",
                mesh.vertices.len()
            ),
        ));
    }

    // Pinned timestamp: DOS epoch (1980-01-01 00:00:00) for byte-determinism.
    // zip::DateTime::default() gives the zeroed DOS epoch without the `time` feature.
    let fixed_time = zip::DateTime::default();
    let entry_opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(fixed_time);

    // ZipWriter requires Write + Seek; build into an in-memory Cursor first.
    let mut cursor = Cursor::new(Vec::<u8>::new());
    {
        let mut zw = ZipWriter::new(&mut cursor);

        // ── [Content_Types].xml ──────────────────────────────────────────────
        zw.start_file("[Content_Types].xml", entry_opts)?;
        zw.write_all(
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
              <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
              <Default Extension=\"rels\" \
                ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
              <Default Extension=\"model\" \
                ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\
              </Types>",
        )?;

        // ── _rels/.rels ──────────────────────────────────────────────────────
        zw.start_file("_rels/.rels", entry_opts)?;
        zw.write_all(
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
              <Relationships \
                xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
              <Relationship Id=\"rel0\" \
                Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\" \
                Target=\"/3D/3dmodel.model\"/>\
              </Relationships>",
        )?;

        // ── 3D/3dmodel.model ─────────────────────────────────────────────────
        zw.start_file("3D/3dmodel.model", entry_opts)?;
        zw.write_all(
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
              <model unit=\"millimeter\" \
                xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\
              <resources>",
        )?;
        // Emit <basematerials> resource when a per-body color is present (δ).
        if let Some(c) = opts.color {
            let mut color_buf = String::with_capacity(64);
            let _ = std::fmt::write(
                &mut color_buf,
                format_args!(
                    "<basematerials id=\"2\"><base name=\"reify\" \
                     displaycolor=\"#{:02X}{:02X}{:02X}FF\"/></basematerials>",
                    c.r, c.g, c.b
                ),
            );
            zw.write_all(color_buf.as_bytes())?;
        }
        // Object tag: add pid/pindex when a color material resource was emitted.
        if opts.color.is_some() {
            zw.write_all(b"<object id=\"1\" type=\"model\" pid=\"2\" pindex=\"0\"><mesh><vertices>")?;
        } else {
            zw.write_all(b"<object id=\"1\" type=\"model\"><mesh><vertices>")?;
        }

        // One <vertex x="…" y="…" z="…"/> per xyz triple in the vertex buffer.
        let n_verts = mesh.vertices.len() / 3;
        let mut line_buf = String::with_capacity(80);
        for i in 0..n_verts {
            let v = mesh_vertex(&mesh.vertices, i as u32).ok_or_else(|| {
                Error::new(ErrorKind::InvalidData, format!("vertex index {i} out of bounds"))
            })?;
            line_buf.clear();
            // Metres → millimetres, so the emitted coordinates match the
            // `unit="millimeter"` declared above. See `MM_PER_METRE_F32`.
            //
            // Multiply in f32, NOT via an `f64::from(v) * 1000.0` promotion:
            // the f32 re-rounding is what lands `0.030 m` back on `30` instead
            // of printing `29.999999329447746`. That is measured, and the
            // reasoning is written out on `MM_PER_METRE_F32` — do not "fix" it
            // to f64 without re-reading it.
            //
            // Using std::fmt::Write on String is infallible.
            let _ = std::fmt::write(
                &mut line_buf,
                format_args!(
                    "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
                    v[0] * MM_PER_METRE_F32,
                    v[1] * MM_PER_METRE_F32,
                    v[2] * MM_PER_METRE_F32
                ),
            );
            zw.write_all(line_buf.as_bytes())?;
        }

        zw.write_all(b"</vertices><triangles>")?;

        // One <triangle v1="…" v2="…" v3="…"/> per index triple.
        for chunk in mesh.indices.chunks_exact(3) {
            // Validate indices (reuse triangle_verts OOB check).
            let _ = triangle_verts(&mesh.vertices, chunk)?;
            line_buf.clear();
            let _ = std::fmt::write(
                &mut line_buf,
                format_args!(
                    "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                    chunk[0], chunk[1], chunk[2]
                ),
            );
            zw.write_all(line_buf.as_bytes())?;
        }

        zw.write_all(
            b"</triangles></mesh></object></resources>\
              <build><item objectid=\"1\"/></build></model>",
        )?;

        zw.finish()?;
    }

    // Copy the complete in-memory ZIP to the outer (non-Seek) writer.
    writer.write_all(cursor.get_ref())?;

    // Warning gate: fire iff color absent AND a material/color flag is set.
    // When color is present the basematerials resource was already emitted —
    // no honest no-op; suppress the warning (PRD §7.4 invariant).
    let mut warnings = Vec::new();
    if opts.color.is_none() && (opts.include_materials || opts.include_colors) {
        warnings.push(ThreeMfWarning::NoMaterials);
    }
    Ok(warnings)
}

#[cfg(test)]
mod tests;
