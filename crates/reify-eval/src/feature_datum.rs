//! Feature → datum projection (geometric-relations ε).
//!
//! Builds the deduplicated bundle of datums a realized feature projects onto
//! (the "real missing bridge", PRD §7.2 / design §2.2): `feature.<projection>
//! : Datum`, total downward per the datum lattice. The provenance of a bundle
//! is the union of
//!
//!   * **analytic classification** — `BRepAdaptor_*` → `GeomAbs_*` → `.Axis()`
//!     extraction per sub-face / sub-edge (via the kernel's
//!     [`FaceAnalyticDatum`] / [`EdgeAnalyticDatum`] queries), and
//!   * **construction-history datum-traits** — `Revolute → Axis`,
//!     `Extruded → Direction` read from the topology attribute table,
//!
//! canonicalized by geometric equivalence (coaxial / coplanar / coincident
//! merge within `tol = max(confusion_floor, localTol(A), localTol(B))`).
//!
//! This module owns ε's datum-equivalence + dedup primitive so that ζ (which
//! depends on both γ and ε) can reuse the **same** primitive — fulfilling the
//! design §2.3 coherence law by shared code rather than duplicated magic
//! numbers.
//!
//! # Status
//!
//! Pre-2 scaffolding: this is the registered module path the ε GREEN steps
//! (6 / 8 / 10 / 12) fill in. The equivalence predicates (`axes_coaxial`,
//! `planes_coplanar`, `points_coincident`), the `Datum` carrier, `dedup_datums`,
//! `dedup_tolerance`, and `feature_datum_bundle` land in those steps alongside
//! their RED tests.
//!
//! [`FaceAnalyticDatum`]: reify_ir::GeometryQuery::FaceAnalyticDatum
//! [`EdgeAnalyticDatum`]: reify_ir::GeometryQuery::EdgeAnalyticDatum

use crate::sweep_classifier::SweptKind;
use reify_core::vecmath::{self, cross3, dot3, norm3, sub3};
use reify_core::{Diagnostic, DiagnosticCode};
use reify_ir::datum_projection::FeatureDatumMember;
use reify_ir::kernel_calls;
use reify_ir::{
    AnalyticDatum, DatumAttrs, DatumForm, GeometryHandleId, GeometryKernel, GeometryQuery,
    UnitVec3, Value,
};

/// SI-metre fallback length scale used to convert the linear dedup tolerance
/// into a scale-aware angular tolerance (design §2.3:
/// `ang_tol ≈ lin_tol / characteristic_length`, deliberately **not** OCCT's
/// `Precision::Angular`).
///
/// The characteristic length is the separation of the two datums' reference
/// points: an angular misalignment `θ` between two would-be-coincident datums
/// produces a linear drift of about `separation · θ` at those points, so
/// allowing `lin_tol` of drift permits `θ ≤ lin_tol / separation`. When the
/// reference points are (near-)coincident the separation cannot supply the
/// scale, so it is floored at this value (1 m, the SI unit) instead of dividing
/// by zero. The companion point-on-line / point-on-plane *linear* check is the
/// precise positional arbiter; this angular term is the parallelism gate that
/// rejects datums meeting at a point but oriented differently.
const ANGULAR_REFERENCE_LENGTH_M: f64 = 1.0;

/// Lower bound the feature-datum dedup tolerance can never fall below: OCCT's
/// `Precision::Confusion()` (~0.1 µm), reused via the kernel-pinned
/// [`reify_ir::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M`] constant (itself asserted
/// equal to OCCT `Precision::Confusion()` by a reify-kernel-occt test) rather
/// than minting a fresh magic number — so ε and the kernel share one confusion
/// floor (design §2.3 coherence law).
const CONFUSION_FLOOR_M: f64 = reify_ir::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M;

/// Pure geometric core of an axis datum (an infinite line): a reference point
/// and a direction, both in SI-metre kernel coordinates. The direction is a
/// *line orientation* — compared up to sign — not an oriented ray.
///
/// Distinct from the richer `Datum` carrier, which also carries the analytic
/// attributes of its source; this is just the geometry the equivalence
/// predicates compute over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AxisGeom {
    pub(crate) origin: [f64; 3],
    pub(crate) direction: [f64; 3],
}

/// Pure geometric core of a plane datum: a reference point and a normal, both
/// in SI-metre kernel coordinates. The normal is compared up to sign (an
/// *unsigned* plane), so a plane and its flip are coplanar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlaneGeom {
    pub(crate) origin: [f64; 3],
    pub(crate) normal: [f64; 3],
}

#[inline]
fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    norm3(sub3(a, b))
}

/// `v` scaled to unit length, or `v` unchanged when [`vecmath::normalize3`]
/// refuses it (too small to normalise, or non-finite), so the predicates
/// below degrade predictably rather than producing NaN. Datum directions
/// arriving from the analytic FFI are already unit, so this is defensive.
#[inline]
fn unit_or_unchanged(v: [f64; 3]) -> [f64; 3] {
    vecmath::normalize3(v).unwrap_or(v)
}

/// Scale-aware angular tolerance for a comparison whose reference points are
/// `separation` apart — see [`ANGULAR_REFERENCE_LENGTH_M`].
#[inline]
fn angular_tol(separation: f64, lin_tol: f64) -> f64 {
    lin_tol / separation.max(ANGULAR_REFERENCE_LENGTH_M)
}

/// Two axes are **coaxial** iff they lie on the same infinite line: their
/// directions are parallel *up to sign* (within the scale-aware angular tol)
/// AND each reference point lies on the other's line within `lin_tol`.
///
/// Sign-insensitive by construction — `|da × db|` ignores the relative sense —
/// which is the property B8 relies on (a revolved rectangle's two end-arc
/// circles carry opposite-sense axis directions on one shared line).
pub(crate) fn axes_coaxial(a: AxisGeom, b: AxisGeom, lin_tol: f64) -> bool {
    let da = unit_or_unchanged(a.direction);
    let db = unit_or_unchanged(b.direction);
    // (1) Directions parallel up to sign: |da × db| = sin(angle) for unit dirs.
    let separation = dist3(a.origin, b.origin);
    if norm3(cross3(da, db)) > angular_tol(separation, lin_tol) {
        return false;
    }
    // (2) Each reference point lies on the other's infinite line: the
    //     perpendicular distance |Δ × dir| (dir unit) is within the linear tol.
    let perp_b = norm3(cross3(sub3(b.origin, a.origin), da));
    let perp_a = norm3(cross3(sub3(a.origin, b.origin), db));
    perp_b <= lin_tol && perp_a <= lin_tol
}

/// Two planes are **coplanar** iff they are the same unsigned plane: their
/// normals are parallel *up to sign* (within the scale-aware angular tol) AND a
/// reference point of one lies on the other within `lin_tol` (the perpendicular
/// point-to-plane distance `|Δ · n|`, itself sign-insensitive).
pub(crate) fn planes_coplanar(a: PlaneGeom, b: PlaneGeom, lin_tol: f64) -> bool {
    let na = unit_or_unchanged(a.normal);
    let nb = unit_or_unchanged(b.normal);
    let separation = dist3(a.origin, b.origin);
    if norm3(cross3(na, nb)) > angular_tol(separation, lin_tol) {
        return false;
    }
    dot3(sub3(b.origin, a.origin), na).abs() <= lin_tol
}

/// Two points are **coincident** iff their separation is within `lin_tol`.
pub(crate) fn points_coincident(a: [f64; 3], b: [f64; 3], lin_tol: f64) -> bool {
    dist3(a, b) <= lin_tol
}

/// Two directions are **parallel up to sign** — the equivalence used to dedup
/// [`Datum::Direction`] candidates (e.g. several sub-faces reporting the same
/// extrusion direction). Positionless, so the angular tolerance falls back to
/// the [`ANGULAR_REFERENCE_LENGTH_M`] floor.
pub(crate) fn directions_parallel(a: [f64; 3], b: [f64; 3], lin_tol: f64) -> bool {
    let na = unit_or_unchanged(a);
    let nb = unit_or_unchanged(b);
    norm3(cross3(na, nb)) <= angular_tol(0.0, lin_tol)
}

/// A datum candidate in a feature's projection bundle (geometric-relations ε),
/// tagged by projection kind. Carries the pure geometry the equivalence
/// predicates compare, plus the [`DatumAttrs`] of its analytic source surface
/// or curve (radius, semi-angle, apex, minor radius; PRD
/// docs/prds/v0_6/geometry-algebra-solver-unification.md §7.1).
///
/// The attributes ride beside the datum, never in its `Value`: the `.axis` /
/// `.plane` / `.point` / `.dir` projections yield geometry only. `attrs` is
/// `None` for a construction-history datum, which has no analytic source.
///
/// A plane's signed offset is the derived quantity `origin · normal`, computed
/// on demand rather than stored as a redundant, drift-prone field.
///
/// Directions and normals are [`UnitVec3`], minted where a candidate enters the
/// bundle: a degenerate one is no datum at all, never a carrier with an `Undef`
/// direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Datum {
    /// Axis / line datum — cylinder, cone, revolute history, or a
    /// line / circle / ellipse edge.
    Axis {
        origin: [f64; 3],
        direction: UnitVec3,
        attrs: Option<DatumAttrs>,
    },
    /// Plane datum — a planar face.
    Plane {
        origin: [f64; 3],
        normal: UnitVec3,
        attrs: Option<DatumAttrs>,
    },
    /// Point datum — a sphere centre or vertex.
    Point {
        position: [f64; 3],
        attrs: Option<DatumAttrs>,
    },
    /// Direction datum — an extrusion direction.
    Direction { direction: UnitVec3 },
}

impl Datum {
    /// The analytic attributes of this datum's source, or `None` for a datum
    /// with no analytic source (construction history, an extrusion direction).
    pub fn attrs(&self) -> Option<DatumAttrs> {
        match self {
            Datum::Axis { attrs, .. } | Datum::Plane { attrs, .. } | Datum::Point { attrs, .. } => {
                *attrs
            }
            Datum::Direction { .. } => None,
        }
    }

    /// Replace the attributes of a datum kind that carries them; a direction
    /// carries none and is left unchanged.
    fn set_attrs(&mut self, new: Option<DatumAttrs>) {
        match self {
            Datum::Axis { attrs, .. } | Datum::Plane { attrs, .. } | Datum::Point { attrs, .. } => {
                *attrs = new;
            }
            Datum::Direction { .. } => {}
        }
    }

    /// Two datums are equivalent iff they are the **same kind** and their
    /// geometry coincides under the step-6 equivalence at `lin_tol`. Different
    /// kinds never merge — dedup is kind-partitioned.
    fn equivalent_to(&self, other: &Datum, lin_tol: f64) -> bool {
        match (self, other) {
            (
                Datum::Axis {
                    origin: oa,
                    direction: da,
                    ..
                },
                Datum::Axis {
                    origin: ob,
                    direction: db,
                    ..
                },
            ) => axes_coaxial(
                AxisGeom {
                    origin: *oa,
                    direction: da.components(),
                },
                AxisGeom {
                    origin: *ob,
                    direction: db.components(),
                },
                lin_tol,
            ),
            (
                Datum::Plane {
                    origin: oa,
                    normal: na,
                    ..
                },
                Datum::Plane {
                    origin: ob,
                    normal: nb,
                    ..
                },
            ) => planes_coplanar(
                PlaneGeom {
                    origin: *oa,
                    normal: na.components(),
                },
                PlaneGeom {
                    origin: *ob,
                    normal: nb.components(),
                },
                lin_tol,
            ),
            (Datum::Point { position: pa, .. }, Datum::Point { position: pb, .. }) => {
                points_coincident(*pa, *pb, lin_tol)
            }
            (Datum::Direction { direction: da }, Datum::Direction { direction: db }) => {
                directions_parallel(da.components(), db.components(), lin_tol)
            }
            _ => false,
        }
    }
}

/// Deduplicate a datum bundle by geometric equivalence (design §2.3): cross-kind
/// candidates never merge, and within each kind candidates are canonicalized by
/// the step-6 equivalence at `lin_tol`, **first-representative-wins** — the
/// first occurrence is kept and later equivalents are dropped, preserving the
/// relative order of the survivors. The representative keeps its attributes'
/// form, and each attribute scalar survives only while every merged candidate
/// that also carries it agrees ([`reconcile_attrs`]).
fn dedup_datums(datums: Vec<Datum>, lin_tol: f64) -> Vec<Datum> {
    let mut canonical: Vec<Datum> = Vec::new();
    for d in datums {
        match canonical.iter_mut().find(|c| c.equivalent_to(&d, lin_tol)) {
            Some(rep) => {
                let merged = reconcile_attrs(rep.attrs(), d.attrs(), lin_tol);
                rep.set_attrs(merged);
            }
            None => canonical.push(d),
        }
    }
    canonical
}

/// Fold a merged candidate's attributes `other` into its representative's
/// `rep`. `None` on either side leaves `rep` unchanged; otherwise the form is
/// `rep`'s, and each scalar `rep` carries is kept only if `other` lacks it or
/// agrees within tolerance (`lin_tol` for the radii and the apex point,
/// [`angular_tol`] for the semi-angle), else cleared. A scalar `rep` lacks is
/// never imported.
fn reconcile_attrs(
    rep: Option<DatumAttrs>,
    other: Option<DatumAttrs>,
    lin_tol: f64,
) -> Option<DatumAttrs> {
    let (Some(rep), Some(other)) = (rep, other) else {
        return rep;
    };
    let scalar = |mine: Option<f64>, theirs: Option<f64>, tol: f64| match (mine, theirs) {
        (Some(m), Some(t)) => ((m - t).abs() <= tol).then_some(m),
        (mine, _) => mine,
    };
    let apex = match (rep.apex, other.apex) {
        (Some(m), Some(t)) => points_coincident(m, t, lin_tol).then_some(m),
        (mine, _) => mine,
    };
    Some(DatumAttrs {
        form: rep.form,
        radius: scalar(rep.radius, other.radius, lin_tol),
        semi_angle: scalar(rep.semi_angle, other.semi_angle, angular_tol(0.0, lin_tol)),
        apex,
        minor_radius: scalar(rep.minor_radius, other.minor_radius, lin_tol),
    })
}

/// Linear dedup tolerance for comparing two datums whose source sub-shapes carry
/// local modelling tolerances `local_a` / `local_b` (from the
/// `ShapeLocalTolerance` / `BRep_Tool::Tolerance` query): the three-way maximum
/// `max(confusion_floor, local_a, local_b)` (design §2.3 coherence law).
///
/// A clean model — both sub-shapes at/under the [`CONFUSION_FLOOR_M`] floor —
/// collapses to the floor, so machine-precision agreement still merges. A coarse
/// or imprecise sub-shape (large local tolerance) widens the comparison so its
/// own modelling drift does not spuriously split an otherwise-coincident datum.
///
/// **Pairwise primitive vs. bundle-wide application.** This is the *pairwise*
/// formula design §2.3 specifies — the tolerance for comparing one datum `A`
/// against one datum `B`. [`feature_datum_bundle`], however, deliberately folds it
/// into a single **bundle-wide** `lin_tol = max over every queried sub-shape` and
/// reuses that one value for all pairwise comparisons: a conservative v1
/// simplification, not an oversight. The [`Datum`] carrier does not retain its
/// source sub-shape's local tolerance, so a genuine per-pair tol is not
/// reconstructable at dedup time; the accepted trade-off is that a single coarse
/// sub-shape can widen the merge tolerance for otherwise-precise pairs (a bounded
/// over-merge). Tightening this to a true per-pair tol — by threading each datum's
/// source tolerance onto the carrier — is a future refinement; for the clean
/// analytic primitives ε targets (B8 included) every local tol sits at the floor,
/// so the bundle-wide max equals the per-pair max and the distinction is currently
/// moot.
pub(crate) fn dedup_tolerance(local_a: f64, local_b: f64) -> f64 {
    CONFUSION_FLOOR_M.max(local_a).max(local_b)
}

/// The deduplicated datum bundle a realized feature projects onto, grouped by
/// projection target (geometric-relations ε, design §2.2 / PRD §7.2).
///
/// Each group is already canonicalized by [`dedup_datums`] at the bundle's
/// dedup tolerance, so a group of length one is the feature's unambiguous datum
/// for that projection and a group of length ≠ one is the ambiguous /
/// select-a-subfeature case the `feature.<proj>` eval surfaces as a diagnostic.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeatureDatumBundle {
    /// Axis / line datums (cylinder, cone, line/circle/ellipse edge, revolution
    /// history) → `feature.axis`.
    pub axes: Vec<Datum>,
    /// Plane datums (planar face) → `feature.plane`.
    pub planes: Vec<Datum>,
    /// Point datums (sphere centre, vertex) → `feature.point`.
    pub points: Vec<Datum>,
    /// Direction datums (extrusion direction) → `feature.dir`.
    pub directions: Vec<Datum>,
    /// The forms of the feature's sub-shapes that have no datum in the lattice
    /// (a torus, an unparameterized surface or curve), each listed once. A
    /// non-unique projection names them (`W_DATUM_ATTRIBUTE_UNAVAILABLE`).
    pub refused: Vec<DatumForm>,
    /// One entry per sub-shape the kernel failed to classify, naming the
    /// failure: its analytic-datum query erred, or its answer did not decode.
    /// The kernel classifies every surface and curve form, so an entry is a
    /// kernel fault or a wire mismatch, never a form. A non-unique projection
    /// reports them in its `FeatureDatumAmbiguous` error.
    pub unclassified: Vec<String>,
}

impl FeatureDatumBundle {
    /// The group `member` projects from.
    fn group(&self, member: FeatureDatumMember) -> &[Datum] {
        match member {
            FeatureDatumMember::Axis => &self.axes,
            FeatureDatumMember::Plane => &self.planes,
            FeatureDatumMember::Point => &self.points,
            FeatureDatumMember::Dir => &self.directions,
        }
    }

    /// The feature's unambiguous datum for `member`: the group's only member
    /// when it has exactly one, else `None`.
    pub fn unique(&self, member: FeatureDatumMember) -> Option<&Datum> {
        match self.group(member) {
            [only] => Some(only),
            _ => None,
        }
    }

    /// Append `other`'s four groups, its refused forms (each form kept once)
    /// and its unclassified sub-shapes. The groups are not re-deduplicated;
    /// see [`FeatureDatumBundle::dedup`].
    pub(crate) fn absorb(&mut self, other: FeatureDatumBundle) {
        self.axes.extend(other.axes);
        self.planes.extend(other.planes);
        self.points.extend(other.points);
        self.directions.extend(other.directions);
        for form in other.refused {
            self.refuse(form);
        }
        self.unclassified.extend(other.unclassified);
    }

    /// Each group deduplicated by [`dedup_datums`] at `lin_tol`.
    pub(crate) fn dedup(self, lin_tol: f64) -> Self {
        FeatureDatumBundle {
            axes: dedup_datums(self.axes, lin_tol),
            planes: dedup_datums(self.planes, lin_tol),
            points: dedup_datums(self.points, lin_tol),
            directions: dedup_datums(self.directions, lin_tol),
            refused: self.refused,
            unclassified: self.unclassified,
        }
    }

    /// Append `d` to the group its kind projects to.
    fn push(&mut self, d: Datum) {
        match d {
            Datum::Axis { .. } => self.axes.push(d),
            Datum::Plane { .. } => self.planes.push(d),
            Datum::Point { .. } => self.points.push(d),
            Datum::Direction { .. } => self.directions.push(d),
        }
    }

    /// Classify a sub-shape by its analytic-datum `query` and place the decoded
    /// answer ([`place_analytic`]); a query or decode error is recorded in
    /// [`FeatureDatumBundle::unclassified`], named by the query itself (which
    /// says face or edge and carries the sub-shape's handle).
    fn classify(&mut self, kernel: &mut dyn GeometryKernel, query: &GeometryQuery) {
        let answer = match kernel.query(query) {
            Ok(wire) => AnalyticDatum::from_wire(&wire).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        match answer.map(|a| (place_analytic(&a), a.form())) {
            Ok((Placement::Candidate(d), _)) => self.push(d),
            Ok((Placement::NotACandidate, _)) => {}
            Ok((Placement::Refused, form)) => self.refuse(form),
            Err(e) => self.unclassified.push(format!("{query:?}: {e}")),
        }
    }

    /// Record `form` as refused, once.
    fn refuse(&mut self, form: DatumForm) {
        if !self.refused.contains(&form) {
            self.refused.push(form);
        }
    }
}

/// Build a realized feature's deduplicated datum bundle from the **union** of
/// analytic classification and construction-history datum-traits (design §2.2):
///
///  1. **analytic** — enumerate the feature's sub-faces / sub-edges
///     (`extract_faces` / `extract_edges`), classify each via the kernel's
///     [`FaceAnalyticDatum`] / [`EdgeAnalyticDatum`] queries, and map the
///     decoded [`AnalyticDatum`] onto the datum lattice with its attributes
///     ([`place_analytic`]). A straight edge contributes nothing: a line is
///     not a feature's symmetry axis. A form with no lattice datum — a torus,
///     or a `GeomAbs_SurfaceOfRevolution` face — contributes no candidate and
///     is recorded in [`FeatureDatumBundle::refused`]; a query or decode error
///     is recorded in [`FeatureDatumBundle::unclassified`].
///  2. **construction history** — the recovered [`SweptKind`] contributes the
///     revolution **Axis** (`Revolve`) or extrusion **Direction** (`Extrude`),
///     restoring robustness for the non-analytic tail (PRD §7.2: "analytic ∪
///     construction-history").
///
/// Candidates are partitioned by projection target and each group is
/// deduplicated by geometric equivalence ([`dedup_datums`]) at
/// `lin_tol = max(confusion_floor, localTol of every queried sub-shape)` — a
/// **deliberately conservative bundle-wide** fold of [`dedup_tolerance`] over each
/// sub-shape's `ShapeLocalTolerance` (sub-shapes whose tolerance query fails fall
/// back to the confusion floor). This is a v1 simplification of design §2.3's
/// *per-pair* `max(floor, localTol(A), localTol(B))`: the [`Datum`] carrier does
/// not retain its source tolerance, so one coarse sub-shape widens the merge
/// tolerance for all pairs (a bounded over-merge accepted for now — see
/// [`dedup_tolerance`]). For the clean analytic primitives ε targets every local
/// tol sits at the floor, so the two schemes coincide.
///
/// `history` is the feature's recovered swept-body classification (obtained by
/// the caller via `Engine::swept_kind_table().lookup(feature_handle)`), or
/// `None` when the feature is not a recognised swept body. The axis/direction
/// geometry lives in the `SweptKindTable` rather than the role-only
/// `TopologyAttributeTable`, so the recovered [`SweptKind`] — not the attribute
/// table — is ε's construction-history input.
///
/// [`FaceAnalyticDatum`]: reify_ir::GeometryQuery::FaceAnalyticDatum
/// [`EdgeAnalyticDatum`]: reify_ir::GeometryQuery::EdgeAnalyticDatum
pub fn feature_datum_bundle(
    feature_handle: GeometryHandleId,
    kernel: &mut dyn GeometryKernel,
    history: Option<&SweptKind>,
) -> FeatureDatumBundle {
    let mut bundle = FeatureDatumBundle::default();
    // Bundle-wide linear tolerance, folded from each queried sub-shape's local
    // modelling tolerance; seeded at the confusion floor.
    let mut lin_tol = dedup_tolerance(0.0, 0.0);

    // (1a) Analytic sub-FACE datums.
    if let Ok(faces) = kernel_calls::extract_faces(kernel, feature_handle) {
        for f in faces {
            bundle.classify(kernel, &GeometryQuery::FaceAnalyticDatum(f));
            lin_tol = dedup_tolerance(lin_tol, local_tolerance(kernel, f));
        }
    }
    // (1b) Analytic sub-EDGE datums.
    if let Ok(edges) = kernel_calls::extract_edges(kernel, feature_handle) {
        for e in edges {
            bundle.classify(kernel, &GeometryQuery::EdgeAnalyticDatum(e));
            lin_tol = dedup_tolerance(lin_tol, local_tolerance(kernel, e));
        }
    }
    // (2) Construction-history datum-trait (Revolve → Axis, Extrude → Direction).
    if let Some(d) = history.and_then(swept_kind_datum_trait) {
        bundle.push(d);
    }

    // (3) Dedup each projection group.
    bundle.dedup(lin_tol)
}

/// `sub`'s local modelling tolerance (`ShapeLocalTolerance`), or `0.0`, which
/// [`dedup_tolerance`] floors, when the query fails.
fn local_tolerance(kernel: &mut dyn GeometryKernel, sub: GeometryHandleId) -> f64 {
    kernel
        .query(&GeometryQuery::ShapeLocalTolerance(sub))
        .ok()
        .and_then(|t| t.as_f64())
        .unwrap_or(0.0)
}

/// Project a realized feature's deduplicated [`FeatureDatumBundle`] to the single
/// datum named by `member` — the resolve-time refinement the `feature.<proj>`
/// eval performs (geometric-relations ε, design §7.2).
///
/// Each bundle group is already canonicalized by geometric equivalence
/// ([`dedup_datums`]), so the group's length is the refinement's discriminant
/// ([`FeatureDatumBundle::unique`]):
///
///   * **exactly one** candidate ⇒ the feature's unambiguous datum for that
///     projection, returned as its runtime [`Value`] carrier (`Value::Axis` /
///     `Plane` / `Point` / `Direction`) with NO diagnostic — the unambiguous arm
///     of the `Axis | Axis?` refinement; or
///   * **zero or many** ⇒ the ambiguous arm: a
///     [`DiagnosticCode::FeatureDatumAmbiguous`] `Severity::Error`
///     select-a-subfeature diagnostic is pushed and the projection evaluates to
///     [`Value::Undef`] (the runtime analogue of β's compile-time poison literal).
///     The error names the bundle's
///     [`unclassified`](FeatureDatumBundle::unclassified) sub-shapes, if any.
///     Each of the bundle's [`refused`](FeatureDatumBundle::refused) forms then
///     adds one [`DiagnosticCode::DatumAttributeUnavailable`] warning naming it.
pub fn feature_datum_projection(
    bundle: &FeatureDatumBundle,
    member: FeatureDatumMember,
    diagnostics: &mut Vec<Diagnostic>,
) -> Value {
    if let Some(only) = bundle.unique(member) {
        return datum_to_value(only);
    }
    let group = bundle.group(member);
    let name = member.as_str();
    let detail = if group.is_empty() {
        format!("no {name} datum")
    } else {
        format!("{} candidate {name} datums", group.len())
    };
    let unclassified = match bundle.unclassified.as_slice() {
        [] => String::new(),
        [only] => format!(", and one sub-shape the kernel could not classify ({only})"),
        [first, ..] => format!(
            ", and {} sub-shapes the kernel could not classify (first: {first})",
            bundle.unclassified.len()
        ),
    };
    diagnostics.push(
        Diagnostic::error(format!(
            "ambiguous feature datum projection '.{name}': the feature carries \
             {detail}{unclassified} — select a sub-feature to disambiguate"
        ))
        .with_code(DiagnosticCode::FeatureDatumAmbiguous),
    );
    push_refused_forms(bundle, name, diagnostics);
    Value::Undef
}

/// One coded `W_DATUM_ATTRIBUTE_UNAVAILABLE` warning per refused form of
/// `bundle`, naming the projection `member` and the form: why a non-unique
/// projection may lack the datum the user expected.
fn push_refused_forms(
    bundle: &FeatureDatumBundle,
    member: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let code = DiagnosticCode::DatumAttributeUnavailable;
    let mnemonic = code
        .mnemonic()
        .expect("DatumAttributeUnavailable carries a mnemonic");
    for form in &bundle.refused {
        let kind = match form {
            DatumForm::Surface(_) => "surface",
            DatumForm::Curve(_) => "curve",
        };
        diagnostics.push(
            Diagnostic::warning(format!(
                "{mnemonic}: `.{member}`: the feature's {form} {kind} has no datum in the \
                 analytic datum lattice"
            ))
            .with_code(code),
        );
    }
}

/// Convert a bundle [`Datum`] back into its runtime [`Value`] carrier
/// (`Value::Axis` origin = `Value::Point` of three `Length`s, direction =
/// `Value::Direction`).
///
/// The carrier holds geometry only: the datum's [`DatumAttrs`] ride beside it,
/// never in the `Value` (see the [`Datum`] type note).
pub(crate) fn datum_to_value(d: &Datum) -> Value {
    match d {
        Datum::Axis {
            origin, direction, ..
        } => Value::Axis {
            origin: Box::new(point_value(*origin)),
            direction: Box::new(Value::Direction(*direction)),
        },
        Datum::Plane { origin, normal, .. } => Value::Plane {
            origin: Box::new(point_value(*origin)),
            normal: Box::new(Value::Direction(*normal)),
        },
        Datum::Point { position, .. } => point_value(*position),
        Datum::Direction { direction } => Value::Direction(*direction),
    }
}

/// A 3-component `Value::Point` of `Length`-dimensioned scalars (SI metres).
fn point_value(p: [f64; 3]) -> Value {
    Value::Point(vec![
        Value::length(p[0]),
        Value::length(p[1]),
        Value::length(p[2]),
    ])
}

/// Where a kernel [`AnalyticDatum`] lands in a feature's datum bundle.
enum Placement {
    /// A datum candidate, carrying its source's attributes.
    Candidate(Datum),
    /// A straight edge. A line is a lattice form but not a feature's
    /// rotational-symmetry axis: a box's edges and a revolved body's seam
    /// would otherwise turn every `.axis` ambiguous. It contributes nothing.
    NotACandidate,
    /// A form with no datum in the lattice (a torus, an unparameterized form),
    /// recorded in [`FeatureDatumBundle::refused`].
    Refused,
}

/// Map a kernel [`AnalyticDatum`] onto the datum lattice with its attributes
/// (design §2.2's trait bundle): a cylinder, cone, circle or ellipse is an
/// Axis, a plane a Plane, and a sphere a Point. A circle's and a cylinder's
/// radius, a cone's semi-angle and apex, a sphere's radius, and an ellipse's
/// major (as `radius`) and minor radii ride in the [`DatumAttrs`]. A line is
/// [`Placement::NotACandidate`]; a torus or an unparameterized form is
/// [`Placement::Refused`].
fn place_analytic(d: &AnalyticDatum) -> Placement {
    let form = DatumAttrs::of(d.form());
    let datum = match *d {
        AnalyticDatum::Plane { origin, normal } => Datum::Plane {
            origin,
            normal,
            attrs: Some(form),
        },
        AnalyticDatum::Cylinder {
            origin,
            axis,
            radius,
        } => Datum::Axis {
            origin,
            direction: axis,
            attrs: Some(DatumAttrs {
                radius: Some(radius),
                ..form
            }),
        },
        AnalyticDatum::Cone {
            origin,
            axis,
            semi_angle,
            apex,
        } => Datum::Axis {
            origin,
            direction: axis,
            attrs: Some(DatumAttrs {
                semi_angle: Some(semi_angle),
                apex: Some(apex),
                ..form
            }),
        },
        AnalyticDatum::Sphere { centre, radius } => Datum::Point {
            position: centre,
            attrs: Some(DatumAttrs {
                radius: Some(radius),
                ..form
            }),
        },
        AnalyticDatum::Circle {
            centre,
            axis,
            radius,
        } => Datum::Axis {
            origin: centre,
            direction: axis,
            attrs: Some(DatumAttrs {
                radius: Some(radius),
                ..form
            }),
        },
        AnalyticDatum::Ellipse {
            centre,
            axis,
            major_radius,
            minor_radius,
        } => Datum::Axis {
            origin: centre,
            direction: axis,
            attrs: Some(DatumAttrs {
                radius: Some(major_radius),
                minor_radius: Some(minor_radius),
                ..form
            }),
        },
        AnalyticDatum::Line { .. } => return Placement::NotACandidate,
        AnalyticDatum::Torus { .. } | AnalyticDatum::Unparameterized(_) => {
            return Placement::Refused;
        }
    };
    Placement::Candidate(datum)
}

/// The construction-history datum-trait a recovered [`SweptKind`] contributes
/// to the bundle, if any: a `Revolve` yields its revolution **Axis**; an `Extrude`
/// yields its extrusion **Direction**. A linear sweep (and any future
/// `#[non_exhaustive]` variant) contributes no first-class datum trait in ε,
/// and neither does a degenerate sweep direction: the projection then reports
/// the missing datum as [`DiagnosticCode::FeatureDatumAmbiguous`].
fn swept_kind_datum_trait(kind: &SweptKind) -> Option<Datum> {
    match kind {
        SweptKind::Revolve {
            axis_origin,
            axis_dir,
            ..
        } => UnitVec3::from_vector(*axis_dir)
            .ok()
            .map(|direction| Datum::Axis {
                origin: *axis_origin,
                direction,
                attrs: None,
            }),
        SweptKind::Extrude { axis, .. } => UnitVec3::from_vector(*axis)
            .ok()
            .map(|direction| Datum::Direction { direction }),
        _ => None,
    }
}

#[cfg(test)]
mod equivalence_tests {
    use super::*;

    /// Linear dedup tolerance used across the equivalence tests (1 µm) — wide
    /// enough that the `1e-9` within-tolerance perturbations merge and the
    /// macroscopic (`>= 1`) offsets do not.
    const TOL: f64 = 1e-6;

    fn axis(origin: [f64; 3], direction: [f64; 3]) -> AxisGeom {
        AxisGeom { origin, direction }
    }

    fn plane(origin: [f64; 3], normal: [f64; 3]) -> PlaneGeom {
        PlaneGeom { origin, normal }
    }

    // ----- axes_coaxial -----------------------------------------------------

    #[test]
    fn coaxial_same_line_identical_sense() {
        // Both rays lie on the world Z axis, same direction sense, offset only
        // *along* the shared line — the canonical "same axis" case.
        assert!(axes_coaxial(
            axis([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            axis([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]),
            TOL,
        ));
    }

    #[test]
    fn coaxial_same_line_opposite_sense() {
        // B8's load-bearing case: a revolved rectangle's two end-arc circles
        // share the revolution axis but with OPPOSITE direction sense. A
        // sign-sensitive test would leave two axes and fail B8.
        assert!(axes_coaxial(
            axis([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            axis([0.0, 0.0, 5.0], [0.0, 0.0, -1.0]),
            TOL,
        ));
    }

    #[test]
    fn coaxial_within_tolerance_offset_merges() {
        // Reference point off the shared line by < tol still counts as coaxial.
        assert!(axes_coaxial(
            axis([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            axis([1e-9, 0.0, 5.0], [0.0, 0.0, 1.0]),
            TOL,
        ));
    }

    #[test]
    fn not_coaxial_parallel_but_offset() {
        // Identical direction, but the lines are 1 unit apart — distinct
        // parallel axes, must NOT merge.
        assert!(!axes_coaxial(
            axis([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            axis([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            TOL,
        ));
    }

    #[test]
    fn not_coaxial_skew() {
        // Different direction AND offset origin — skew lines.
        assert!(!axes_coaxial(
            axis([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            axis([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            TOL,
        ));
    }

    #[test]
    fn not_coaxial_crossing_at_origin_different_direction() {
        // Both lines pass through the origin (so a point-on-line check alone
        // would pass) but meet at 90° — the angular gate must reject them.
        assert!(!axes_coaxial(
            axis([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            axis([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            TOL,
        ));
    }

    // ----- planes_coplanar --------------------------------------------------

    #[test]
    fn coplanar_same_normal_sense() {
        // Both the z = 0 plane, anchored at different in-plane points.
        assert!(planes_coplanar(
            plane([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            plane([3.0, 4.0, 0.0], [0.0, 0.0, 1.0]),
            TOL,
        ));
    }

    #[test]
    fn coplanar_opposite_normal_sense() {
        // Same z = 0 plane, opposite normal sense — coplanarity is unsigned.
        assert!(planes_coplanar(
            plane([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            plane([3.0, 4.0, 0.0], [0.0, 0.0, -1.0]),
            TOL,
        ));
    }

    #[test]
    fn coplanar_within_tolerance_offset() {
        assert!(planes_coplanar(
            plane([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            plane([3.0, 4.0, 1e-9], [0.0, 0.0, 1.0]),
            TOL,
        ));
    }

    #[test]
    fn not_coplanar_parallel_offset() {
        // Parallel planes z = 0 and z = 2 — equal normal, distinct offset.
        assert!(!planes_coplanar(
            plane([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            plane([0.0, 0.0, 2.0], [0.0, 0.0, 1.0]),
            TOL,
        ));
    }

    #[test]
    fn not_coplanar_tilted() {
        // z = 0 plane vs y = 0 plane through the same point.
        assert!(!planes_coplanar(
            plane([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            plane([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            TOL,
        ));
    }

    // ----- points_coincident ------------------------------------------------

    #[test]
    fn points_coincident_exact_and_within_tolerance() {
        assert!(points_coincident([1.0, 2.0, 3.0], [1.0, 2.0, 3.0], TOL));
        assert!(points_coincident(
            [1.0, 2.0, 3.0],
            [1.0, 2.0, 3.0 + 1e-9],
            TOL,
        ));
    }

    #[test]
    fn points_not_coincident_beyond_tolerance() {
        assert!(!points_coincident([1.0, 2.0, 3.0], [1.0, 2.0, 4.0], TOL));
    }
}

#[cfg(test)]
mod dedup_tests {
    use super::*;
    use reify_ir::{DatumForm, EdgeCurveKind, FaceSurfaceKind};

    const TOL: f64 = 1e-6;

    fn unit(v: [f64; 3]) -> UnitVec3 {
        UnitVec3::from_vector(v).expect("test direction is non-degenerate")
    }

    fn ax(origin: [f64; 3], direction: [f64; 3]) -> Datum {
        Datum::Axis {
            origin,
            direction: unit(direction),
            attrs: None,
        }
    }

    fn pl(origin: [f64; 3], normal: [f64; 3]) -> Datum {
        Datum::Plane {
            origin,
            normal: unit(normal),
            attrs: None,
        }
    }

    fn count_axes(ds: &[Datum]) -> usize {
        ds.iter()
            .filter(|d| matches!(d, Datum::Axis { .. }))
            .count()
    }

    fn count_planes(ds: &[Datum]) -> usize {
        ds.iter()
            .filter(|d| matches!(d, Datum::Plane { .. }))
            .count()
    }

    #[test]
    fn three_coaxial_axes_collapse_to_one() {
        // Three rays on the world Z axis — identical sense, opposite sense, and
        // offset-along-the-line — are one axis. This is B8's dedup in miniature
        // (the opposite-sense member is the revolved rectangle's far end-arc).
        let ds = dedup_datums(
            vec![
                ax([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                ax([0.0, 0.0, 2.0], [0.0, 0.0, -1.0]),
                ax([0.0, 0.0, -3.0], [0.0, 0.0, 1.0]),
            ],
            TOL,
        );
        assert_eq!(ds.len(), 1, "three coaxial axes must collapse to one");
        assert_eq!(count_axes(&ds), 1);
    }

    #[test]
    fn distinct_axes_do_not_merge() {
        // A genuine disagreement: the Z axis vs an offset, perpendicular X axis.
        // Dedup must not paper over a real conflict by over-merging.
        let ds = dedup_datums(
            vec![
                ax([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                ax([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            ],
            TOL,
        );
        assert_eq!(ds.len(), 2, "non-coaxial axes must stay distinct");
    }

    #[test]
    fn duplicate_coplanar_planes_collapse_to_one() {
        // Same z = 0 plane, opposite normal sense + different in-plane anchor.
        let ds = dedup_datums(
            vec![
                pl([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                pl([5.0, 7.0, 0.0], [0.0, 0.0, -1.0]),
            ],
            TOL,
        );
        assert_eq!(ds.len(), 1, "coplanar planes must collapse to one");
        assert_eq!(count_planes(&ds), 1);
    }

    #[test]
    fn axes_and_planes_never_cross_merge() {
        // An axis and a plane sharing origin + Z geometry are different kinds:
        // dedup is kind-partitioned, so both survive.
        let ds = dedup_datums(
            vec![
                ax([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                pl([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ],
            TOL,
        );
        assert_eq!(ds.len(), 2, "axis and plane must not cross-merge");
        assert_eq!(count_axes(&ds), 1);
        assert_eq!(count_planes(&ds), 1);
    }

    // ----- attributes survive dedup honestly (solver-unification α) --------

    const CYLINDER: DatumForm = DatumForm::Surface(FaceSurfaceKind::Cylinder);
    const CONE: DatumForm = DatumForm::Surface(FaceSurfaceKind::Cone);
    const SPHERE: DatumForm = DatumForm::Surface(FaceSurfaceKind::Sphere);
    const CIRCLE: DatumForm = DatumForm::Curve(EdgeCurveKind::Circle);

    fn with_radius(form: DatumForm, radius: f64) -> Option<DatumAttrs> {
        Some(DatumAttrs {
            radius: Some(radius),
            ..DatumAttrs::of(form)
        })
    }

    fn ax_attrs(origin: [f64; 3], direction: [f64; 3], attrs: Option<DatumAttrs>) -> Datum {
        Datum::Axis {
            origin,
            direction: unit(direction),
            attrs,
        }
    }

    fn pt_attrs(position: [f64; 3], attrs: Option<DatumAttrs>) -> Datum {
        Datum::Point { position, attrs }
    }

    /// The attrs of the one datum `ds` dedups to.
    fn only_attrs(ds: &[Datum]) -> Option<DatumAttrs> {
        assert_eq!(ds.len(), 1, "expected one datum, got {ds:?}");
        ds[0].attrs()
    }

    /// A cylinder face and its two rim circles (one opposite sense) agree on
    /// the radius: one axis, the representative's form, the shared radius.
    #[test]
    fn agreeing_coaxial_candidates_keep_the_representative_form_and_radius() {
        let ds = dedup_datums(
            vec![
                ax_attrs(
                    [0.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0],
                    with_radius(CYLINDER, 0.003),
                ),
                ax_attrs(
                    [0.0, 0.0, 0.01],
                    [0.0, 0.0, 1.0],
                    with_radius(CIRCLE, 0.003),
                ),
                ax_attrs(
                    [0.0, 0.0, -0.01],
                    [0.0, 0.0, -1.0],
                    with_radius(CIRCLE, 0.003),
                ),
            ],
            TOL,
        );
        assert_eq!(only_attrs(&ds), with_radius(CYLINDER, 0.003));
    }

    /// A stepped shaft: two coaxial cylinder faces of different radii merge to
    /// one axis whose radius is cleared, never silently the first one's.
    #[test]
    fn a_disagreeing_merged_radius_is_cleared() {
        let ds = dedup_datums(
            vec![
                ax_attrs(
                    [0.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0],
                    with_radius(CYLINDER, 0.003),
                ),
                ax_attrs(
                    [0.0, 0.0, 0.02],
                    [0.0, 0.0, 1.0],
                    with_radius(CYLINDER, 0.005),
                ),
            ],
            TOL,
        );
        assert_eq!(only_attrs(&ds), Some(DatumAttrs::of(CYLINDER)));
    }

    /// A field the representative lacks is never imported from a merged
    /// candidate: a cone axis keeps its semi-angle and apex, and gains no
    /// radius from a coaxial rim circle.
    #[test]
    fn a_field_the_representative_lacks_is_never_imported() {
        let cone = Some(DatumAttrs {
            semi_angle: Some(0.3),
            apex: Some([0.0, 0.0, 0.04]),
            ..DatumAttrs::of(CONE)
        });
        let ds = dedup_datums(
            vec![
                ax_attrs([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], cone),
                ax_attrs([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], with_radius(CIRCLE, 0.004)),
            ],
            TOL,
        );
        assert_eq!(only_attrs(&ds), cone);
    }

    /// A construction-history axis (attrs `None`) merged into an analytic one
    /// leaves the analytic attributes unchanged.
    #[test]
    fn a_history_axis_leaves_the_analytic_attrs_unchanged() {
        let ds = dedup_datums(
            vec![
                ax_attrs(
                    [0.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0],
                    with_radius(CYLINDER, 0.003),
                ),
                ax_attrs([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], None),
            ],
            TOL,
        );
        assert_eq!(only_attrs(&ds), with_radius(CYLINDER, 0.003));
    }

    /// Coincident sphere centres keep a radius they agree on within the linear
    /// tolerance, and clear one they do not.
    #[test]
    fn coincident_sphere_radii_agree_only_within_tolerance() {
        let centre = [0.001, 0.002, 0.003];
        let close = dedup_datums(
            vec![
                pt_attrs(centre, with_radius(SPHERE, 0.004)),
                pt_attrs(centre, with_radius(SPHERE, 0.004 + 1e-9)),
            ],
            TOL,
        );
        assert_eq!(only_attrs(&close), with_radius(SPHERE, 0.004));

        let far = dedup_datums(
            vec![
                pt_attrs(centre, with_radius(SPHERE, 0.004)),
                pt_attrs(centre, with_radius(SPHERE, 0.005)),
            ],
            TOL,
        );
        assert_eq!(only_attrs(&far), Some(DatumAttrs::of(SPHERE)));
    }
}

#[cfg(test)]
mod dedup_tolerance_tests {
    use super::*;

    /// The confusion floor the dedup tolerance can never fall below: OCCT's
    /// `Precision::Confusion()` (~0.1 µm), reused via the kernel-pinned
    /// `reify_ir::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M` constant rather than a
    /// fresh magic number (design §2.3 coherence — the floor is the same value
    /// the kernel's `point_on_shape` / `contains` defaults already pin to OCCT).
    const FLOOR: f64 = reify_ir::DEFAULT_POINT_ON_SHAPE_TOLERANCE_M;

    #[test]
    fn clean_model_collapses_to_the_confusion_floor() {
        // Both sub-shapes carry sub-floor local tolerances (a clean analytic
        // primitive whose `BRep_Tool::Tolerance` sits at/under the confusion
        // floor): the dedup tolerance is pinned AT the floor, never below it.
        assert_eq!(dedup_tolerance(1e-12, 1e-12), FLOOR);
        assert_eq!(dedup_tolerance(0.0, 0.0), FLOOR);
    }

    #[test]
    fn one_large_local_tolerance_dominates() {
        // A coarse / imprecise sub-shape (large `BRep_Tool::Tolerance`) widens
        // the dedup tolerance above the floor: `max(floor, a, b)` = the large
        // one, regardless of argument order.
        assert_eq!(dedup_tolerance(1e-3, 1e-12), 1e-3);
        assert_eq!(dedup_tolerance(1e-12, 1e-3), 1e-3);
    }

    #[test]
    fn larger_of_two_above_floor_locals_wins() {
        // When both locals exceed the floor the larger dominates — the formula
        // is a plain three-way max, not a sum or an average.
        assert_eq!(dedup_tolerance(5e-4, 2e-3), 2e-3);
    }
}
