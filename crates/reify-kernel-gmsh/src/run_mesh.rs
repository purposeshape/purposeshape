//! The topological meshing sequence (C4): a [`TessellatedBody`] in, a tet
//! [`VolumeMesh`] and the ordinal [`MeshIdentity`] of its boundary out.
//!
//! The meshing worker's one gmsh entry point. Every request runs under the
//! process lock, inside an [`OptionScope`] over every option this crate
//! writes and a model guard that clears gmsh's model on entry and on every
//! exit, so a long-lived process leaves no option and no model behind
//! between requests, failures included. Contract:
//! `docs/prds/v0_6/meshing-service.md` §5 C4–C5 and
//! `docs/prds/fea-on-the-core.md` §6. The model build and the ordinal map
//! live in `crate::discrete_model`, a private module.

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{PI, SQRT_2};
use std::fmt;
use std::marker::PhantomData;

use reify_ir::{
    ElementOrderTag, GeometryError, IdentityBuildError, Mesh, MeshIdentity, MeshStage,
    TessellatedBody, VolumeConnectivity, VolumeMesh,
};

use crate::auto_size::{AutoSizeConfig, auto_mesh_size_from_features};
use crate::discrete_model::{self, ClassifiedModel, OrdinalMap};
use crate::element_codes;
use crate::ffi;
use crate::fill_metrics::{TetFillReport, enclosed_volume_of_surface, tet_fill_report};
use crate::init::{self, GmshGuard};
use crate::log_capture::LogCapture;
use crate::meshable_region;
use crate::option_scope::OptionScope;
use crate::tet_readback::{self, TetReadbackError, TetReadbackFailure};

/// How the element size of a request is chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SizeSpec {
    /// One element size `h` everywhere.
    Uniform { h: f64 },
    /// Today's default: the size `auto_mesh_size_from_features` derives from
    /// the body's smallest triangle edge.
    FromFeatures,
}

/// What a successful request reports beside its mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshDiagnostics {
    /// The element size written to gmsh.
    pub h: f64,
    /// The tetrahedron count the element budget was checked against.
    pub estimated_tets: u64,
    /// The volume mesh's fill report; `None` when its connectivity is malformed.
    pub fill: Option<TetFillReport>,
}

/// Why a topological mesh request was refused. `reify_meshing::MeshError`
/// variant for variant, plus [`GmshMeshError::LibraryUnavailable`], on which
/// a worker exits rather than replies.
#[derive(Debug, Clone, PartialEq)]
pub enum GmshMeshError {
    /// gmsh refused the body at `stage`, with its own message.
    Geometry { stage: MeshStage, message: String },
    /// The body's identity could not be carried through gmsh.
    TopologyInvalid(IdentityBuildError),
    /// gmsh reported success at `stage` but produced nothing.
    EmptyResult { stage: MeshStage },
    /// The estimated tetrahedron count exceeds the budget.
    BudgetExceeded { estimated: u64, budget: u64 },
    /// The element size is not a finite positive length.
    InvalidSize { h: f64 },
    /// gmsh could not be initialised, or is finalized beyond recovery.
    LibraryUnavailable { reason: String },
}

impl From<IdentityBuildError> for GmshMeshError {
    fn from(error: IdentityBuildError) -> Self {
        Self::TopologyInvalid(error)
    }
}

impl fmt::Display for GmshMeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Geometry { stage, message } => {
                write!(f, "gmsh refused the body at {stage}: {message}")
            }
            Self::TopologyInvalid(error) => {
                write!(f, "the body's identity did not survive meshing: {error}")
            }
            Self::EmptyResult { stage } => write!(f, "gmsh produced nothing at {stage}"),
            Self::BudgetExceeded { estimated, budget } => write!(
                f,
                "the mesh would hold an estimated {estimated} tetrahedra, over the budget \
                 of {budget}"
            ),
            Self::InvalidSize { h } => {
                write!(f, "the element size {h} is not a finite positive length")
            }
            Self::LibraryUnavailable { reason } => {
                write!(f, "gmsh is unavailable in this process: {reason}")
            }
        }
    }
}

impl std::error::Error for GmshMeshError {}

/// Meshes `body` into tetrahedra of `order` at the size `size` names, and
/// records which input entity each boundary node lies on.
///
/// `budget` bounds the estimated tetrahedron count; a request over it is
/// refused before the volume is generated. The returned identity has passed
/// [`MeshIdentity::validate`] against `body` and the returned mesh, whose
/// `boundary` is `None` (the identity is the ordinal record; the engine
/// builds the handle-keyed association from it).
// G-allow: the meshing worker's one gmsh entry point; its caller, the worker, lands in δ₂ #12319
pub fn run_mesh_topological(
    body: &TessellatedBody,
    size: SizeSpec,
    order: ElementOrderTag,
    budget: u64,
) -> Result<(VolumeMesh, MeshIdentity, MeshDiagnostics), GmshMeshError> {
    run_sequence(body, size, order, budget, Hook::None)
}

/// [`run_mesh_topological`] with C4 step 4's volume left out, so gmsh's
/// silent zero-tetrahedron `generate(3)` reaches the `EmptyResult` check
/// (behind the stride check). Test-only: compiled under the `test-hooks`
/// feature, which production never enables.
#[cfg(feature = "test-hooks")]
// G-allow: test-hooks probe (feature = "test-hooks"); called only by integration tests, absent from production builds
pub fn run_mesh_topological_omitting_volume(
    body: &TessellatedBody,
    size: SizeSpec,
    order: ElementOrderTag,
    budget: u64,
) -> Result<(VolumeMesh, MeshIdentity, MeshDiagnostics), GmshMeshError> {
    run_sequence(body, size, order, budget, Hook::OmitVolume)
}

/// [`run_mesh_topological`] with every classified surface's triangles merged
/// into the first before the ordinal map reads them, as a classification
/// that joined faces would. The map then answers
/// `TopologyInvalid(SurfaceSpansFaces)` inside the option scope and the
/// model guard, after the model is built: a failure exit no input check can
/// reach. Test-only, like [`run_mesh_topological_omitting_volume`].
#[cfg(feature = "test-hooks")]
// G-allow: test-hooks probe (feature = "test-hooks"); called only by integration tests, absent from production builds
pub fn run_mesh_topological_merging_surfaces(
    body: &TessellatedBody,
    size: SizeSpec,
    order: ElementOrderTag,
    budget: u64,
) -> Result<(VolumeMesh, MeshIdentity, MeshDiagnostics), GmshMeshError> {
    run_sequence(body, size, order, budget, Hook::MergeSurfaces)
}

/// A test-only variation of the sequence; production runs `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hook {
    None,
    /// Builds no volume, neither the input's nor the replacement.
    #[cfg(feature = "test-hooks")]
    OmitVolume,
    /// Merges every classified surface's triangles into the first.
    #[cfg(feature = "test-hooks")]
    MergeSurfaces,
}

impl Hook {
    fn omits_volume(self) -> bool {
        match self {
            Self::None => false,
            #[cfg(feature = "test-hooks")]
            Self::OmitVolume => true,
            #[cfg(feature = "test-hooks")]
            Self::MergeSurfaces => false,
        }
    }

    /// The classified model the ordinal map reads: gmsh's own, or under
    /// `MergeSurfaces`, the first surface given every surface's triangles.
    fn classified(self, model: ClassifiedModel) -> ClassifiedModel {
        #[cfg(feature = "test-hooks")]
        if self == Self::MergeSurfaces {
            let mut model = model;
            let every_triangle = model
                .surfaces
                .iter()
                .flat_map(|surface| surface.triangle_tags.iter().copied())
                .collect();
            if let Some(first) = model.surfaces.first_mut() {
                first.triangle_tags = every_triangle;
            }
            return model;
        }
        model
    }
}

fn run_sequence(
    body: &TessellatedBody,
    size: SizeSpec,
    order: ElementOrderTag,
    budget: u64,
    hook: Hook,
) -> Result<(VolumeMesh, MeshIdentity, MeshDiagnostics), GmshMeshError> {
    body.validate_for_meshing()?;
    let h = resolve_size(body, size)?;
    let mut plan = discrete_model::plan_discrete_model(body)?;
    if hook.omits_volume() {
        plan.entities.retain(|entity| entity.dim < 3);
    }

    let guard = init::lock().map_err(library_unavailable)?;
    init::try_ensure_initialized().map_err(library_unavailable)?;
    // Declaration order is drop order reversed: the model clears first, then
    // the logger stops, then the options rest, all before the lock releases.
    let _options =
        OptionScope::entered(guard.option_scope_witness()).map_err(library_unavailable)?;
    let log_capture = LogCapture::armed(&guard);
    let log = &log_capture;
    let _model = ModelClear::entered(&guard).map_err(|e| failed(log, MeshStage::Model, e))?;

    let at = |stage: MeshStage| move |e: GeometryError| failed(log, stage, e);
    for (option, value) in [
        ("General.NumThreads", 1.0),
        ("Mesh.Algorithm3D", 10.0),
        ("Mesh.MeshSizeMin", h),
        ("Mesh.MeshSizeMax", h),
    ] {
        ffi::option_set_number(option, value).map_err(at(MeshStage::Model))?;
    }

    ffi::model_add("reify_topological_mesh").map_err(at(MeshStage::Model))?;
    discrete_model::push_discrete_model(&guard, body, &plan).map_err(at(MeshStage::Model))?;
    ffi::classify_surfaces(PI, 1, 1, PI, 0).map_err(at(MeshStage::Classify))?;
    ffi::create_geometry(&[]).map_err(at(MeshStage::Geometry))?;
    if !hook.omits_volume() {
        add_volume_if_none_survived().map_err(at(MeshStage::Geometry))?;
    }
    let classified = hook.classified(
        discrete_model::read_classified_model(&guard).map_err(at(MeshStage::Geometry))?,
    );
    let map = discrete_model::map_ordinals(&classified, &body.topology)?;

    // The recovery wrapper annotates its own failures; annotating them again
    // would repeat the captured lines.
    init::mesh_generate_with_recovery(&guard, 2).map_err(|e| unannotated(MeshStage::Surface, e))?;
    let estimated_tets = estimate_tets(body).map_err(at(MeshStage::Surface))?;
    if estimated_tets > budget {
        return Err(GmshMeshError::BudgetExceeded {
            estimated: estimated_tets,
            budget,
        });
    }
    ffi::option_set_number("Mesh.ElementOrder", f64::from(order.polynomial_degree()))
        .map_err(at(MeshStage::Volume))?;
    init::mesh_generate_with_recovery(&guard, 3).map_err(|e| unannotated(MeshStage::Volume, e))?;

    let volume = read_back_volume(log, order)?;
    let identity = read_back_identity(log, &volume.tag_to_idx, &map, body, order)?;
    identity
        .validate(body, &volume.mesh)
        .map_err(IdentityBuildError::Invalid)?;
    let fill = tet_fill_report(&volume.mesh);
    Ok((
        volume.mesh,
        identity,
        MeshDiagnostics {
            h,
            estimated_tets,
            fill,
        },
    ))
}

/// The element size the request names, refused unless it is a finite
/// positive length: gmsh would read anything else as garbage or fall back to
/// its own defaults silently.
fn resolve_size(body: &TessellatedBody, size: SizeSpec) -> Result<f64, GmshMeshError> {
    let h = match size {
        SizeSpec::Uniform { h } => h,
        SizeSpec::FromFeatures => {
            auto_mesh_size_from_features(&body.mesh, AutoSizeConfig::default()).map_err(|e| {
                GmshMeshError::Geometry {
                    stage: MeshStage::Model,
                    message: e.to_string(),
                }
            })?
        }
    };
    if h.is_finite() && h > 0.0 {
        Ok(h)
    } else {
        Err(GmshMeshError::InvalidSize { h })
    }
}

/// The element budget's estimate (C10), read from the surface `generate(2)`
/// just made: the count of regular tetrahedra of edge `h_surf` that fill
/// `V`, `ceil(V / (h_surf³ / (6·√2)))`, where `V` is the volume the surface
/// encloses and `h_surf` its mean triangle edge length. The real surface's
/// edge length carries any local refinement a nominal `h` would miss.
///
/// An estimate, not a bound: gmsh's tetrahedra are neither regular nor all
/// of that edge. `V` falls back to the body mesh's enclosed volume when the
/// generated surface's cannot be computed, and the estimate is 0 (the
/// budget cannot bind) when neither can.
fn estimate_tets(body: &TessellatedBody) -> Result<u64, GeometryError> {
    let (_, triangle_nodes) = ffi::get_elements_by_type(element_codes::TRIANGLE.code)?;
    let (node_tags, coords) = ffi::get_nodes_all()?;
    let index_of: HashMap<u64, u32> = node_tags
        .iter()
        .enumerate()
        .map(|(index, &tag)| (tag, index as u32))
        .collect();
    let indices = triangle_nodes
        .iter()
        .map(|tag| {
            index_of.get(tag).copied().ok_or_else(|| {
                GeometryError::OperationFailed(format!(
                    "{ENTRY_POINT}: a surface triangle references unknown node tag {tag}"
                ))
            })
        })
        .collect::<Result<Vec<u32>, _>>()?;
    let surface = Mesh {
        vertices: coords.iter().map(|&c| c as f32).collect(),
        indices,
        normals: None,
    };
    Ok(regular_tet_estimate(&surface, &body.mesh))
}

fn regular_tet_estimate(surface: &Mesh, fallback: &Mesh) -> u64 {
    let volume = enclosed_volume_of_surface(surface)
        .or_else(|| enclosed_volume_of_surface(fallback))
        .map_or(0.0, f64::abs);
    let edge = mean_edge_length(surface);
    if !(volume > 0.0 && edge > 0.0) {
        return 0;
    }
    let regular_tet = edge.powi(3) / (6.0 * SQRT_2);
    // `as` saturates a float beyond u64::MAX.
    (volume / regular_tet).ceil() as u64
}

/// The mean length of `mesh`'s triangle edges, each triangle's three counted
/// once; 0 for a mesh with no triangle.
fn mean_edge_length(mesh: &Mesh) -> f64 {
    let point = |node: u32| {
        let start = node as usize * 3;
        let p = &mesh.vertices[start..start + 3];
        [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]
    };
    let mut total = 0.0;
    let mut count = 0usize;
    for triangle in mesh.indices.chunks_exact(3) {
        for k in 0..3 {
            let (a, b) = (point(triangle[k]), point(triangle[(k + 1) % 3]));
            total += ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        total / count as f64
    }
}

/// Classification drops the input's volume; without one, `generate(3)`
/// returns zero tetrahedra silently. So a discrete volume over every
/// classified surface takes its place when none survived.
fn add_volume_if_none_survived() -> Result<(), GeometryError> {
    if !ffi::get_entity_tags(3)?.is_empty() {
        return Ok(());
    }
    let surfaces = ffi::get_entity_tags(2)?;
    ffi::add_discrete_entity_tagged(3, -1, &surfaces)?;
    Ok(())
}

/// Clears gmsh's model on entry and again on every drop, so a request
/// starts from and leaves behind an empty model, failures included.
///
/// Borrows the lock ticket for the same reason [`OptionScope`] does: the
/// clear in `drop` must land before the lock releases.
struct ModelClear<'g>(PhantomData<&'g GmshGuard>);

impl<'g> ModelClear<'g> {
    fn entered(_guard: &'g GmshGuard) -> Result<Self, GeometryError> {
        ffi::clear()?;
        Ok(Self(PhantomData))
    }
}

impl Drop for ModelClear<'_> {
    fn drop(&mut self) {
        // Best-effort: a failure cannot be reported from `drop`, and the next
        // request clears on entry anyway.
        let _ = ffi::clear();
    }
}

fn library_unavailable(error: GeometryError) -> GmshMeshError {
    GmshMeshError::LibraryUnavailable {
        reason: error.to_string(),
    }
}

/// An FFI failure at `stage`, with gmsh's captured messages folded in.
fn failed(log: &LogCapture<'_>, stage: MeshStage, error: GeometryError) -> GmshMeshError {
    unannotated(stage, log.annotate(error))
}

fn unannotated(stage: MeshStage, error: GeometryError) -> GmshMeshError {
    GmshMeshError::Geometry {
        stage,
        message: error.to_string(),
    }
}

/// The volume mesh read back, with gmsh's node tag -> mesh index map.
struct VolumeReadback {
    mesh: VolumeMesh,
    tag_to_idx: HashMap<u64, u32>,
}

/// C4 step 7's nodes and tetrahedra. An empty tet buffer (after the stride
/// check) is `EmptyResult` at the volume stage.
fn read_back_volume(
    log: &LogCapture<'_>,
    order: ElementOrderTag,
) -> Result<VolumeReadback, GmshMeshError> {
    let at = |e: GeometryError| failed(log, MeshStage::ReadBack, e);
    let nodes = meshable_region::read_back_nodes(ENTRY_POINT).map_err(at)?;
    let tets =
        tet_readback::read_tet_connectivity_typed(order).map_err(|failure| match failure {
            TetReadbackFailure::Readback(TetReadbackError::Empty) => GmshMeshError::EmptyResult {
                stage: MeshStage::Volume,
            },
            TetReadbackFailure::Readback(error) => {
                at(error.into_geometry_error(ENTRY_POINT, order))
            }
            TetReadbackFailure::Ffi(error) => at(error),
        })?;
    let indices =
        meshable_region::remap_connectivity(ENTRY_POINT, &tets, &nodes.tag_to_idx).map_err(at)?;
    Ok(VolumeReadback {
        mesh: VolumeMesh {
            vertices: nodes.vertices,
            connectivity: VolumeConnectivity::Tet { indices, order },
            normals: None,
            boundary: None,
        },
        tag_to_idx: nodes.tag_to_idx,
    })
}

/// The name this sequence's read-back errors carry.
const ENTRY_POINT: &str = "run_mesh_topological";

/// C4 step 7's identity: each child surface's boundary triangles (corners
/// only, for either order) under its face, and each node gmsh classified on
/// a mapped point, curve or surface under that entity.
fn read_back_identity(
    log: &LogCapture<'_>,
    tag_to_idx: &HashMap<u64, u32>,
    map: &OrdinalMap,
    body: &TessellatedBody,
    order: ElementOrderTag,
) -> Result<MeshIdentity, GmshMeshError> {
    let at = |e: GeometryError| failed(log, MeshStage::ReadBack, e);
    let index_of = |tag: u64| {
        tag_to_idx.get(&tag).copied().ok_or_else(|| {
            at(GeometryError::OperationFailed(format!(
                "{ENTRY_POINT}: gmsh element references unknown node tag {tag}"
            )))
        })
    };
    let codes = tet_readback::gmsh_element_codes(order);
    let mut face_triangles = vec![Vec::new(); body.topology.face_count() as usize];
    for (&surface, &face) in &map.surfaces {
        let (_, nodes) = ffi::get_elements_by_type_on(codes.triangle.code, surface).map_err(at)?;
        for element in nodes.chunks_exact(codes.triangle.nodes) {
            let corners = [
                index_of(element[0])?,
                index_of(element[1])?,
                index_of(element[2])?,
            ];
            face_triangles[face as usize].push(corners);
        }
    }
    let mut node_entity = BTreeMap::new();
    let classified = map
        .points
        .keys()
        .map(|&tag| (0, tag))
        .chain(map.curves.keys().map(|&tag| (1, tag)))
        .chain(map.surfaces.keys().map(|&tag| (2, tag)));
    for (dim, tag) in classified {
        let Some(entity) = map.entity(dim, tag) else {
            continue;
        };
        let (nodes, _) = ffi::get_nodes_at_entity(dim, tag).map_err(at)?;
        for node in nodes {
            node_entity.insert(index_of(node)?, entity);
        }
    }
    Ok(MeshIdentity {
        node_entity,
        face_triangles,
    })
}
